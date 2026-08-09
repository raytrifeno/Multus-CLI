pub mod compress;
pub mod encrypt;
pub mod images_to_pdf;
pub mod merge;
pub mod reorder;
pub mod split;
pub mod watermark;

use lopdf::{Document, Object, ObjectId};
use std::fs;
use std::path::Path;

use crate::types::{PdfToolError, Result};

/// Page attributes a page may inherit from its ancestors in the page tree.
const INHERITABLE_PAGE_KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Loads a PDF and rejects the inputs no command in this tool can rewrite safely.
///
/// `lopdf` happily loads a password-protected document without decrypting it, so
/// every rewrite path then writes the still-encrypted objects back out as a
/// broken file while reporting success. Refuse those up front instead.
pub(crate) fn load_pdf_bytes(bytes: &[u8], input_path: &Path) -> Result<Document> {
    let doc = Document::load_mem(bytes).map_err(|_| {
        PdfToolError::new(format!(
            "Failed to read document: '{}'",
            input_path.display()
        ))
    })?;
    ensure_usable(&doc, input_path)?;
    Ok(doc)
}

pub(crate) fn load_pdf_file(input_path: &Path) -> Result<Document> {
    let bytes = fs::read(input_path).map_err(|e| {
        PdfToolError::new(format!(
            "Failed to open file: '{}': {e}",
            input_path.display()
        ))
    })?;
    load_pdf_bytes(&bytes, input_path)
}

fn ensure_usable(doc: &Document, input_path: &Path) -> Result<()> {
    if doc.is_encrypted() {
        return Err(PdfToolError::new(format!(
            "'{}' is password-protected. Remove the password first, then run this command again.",
            input_path.display()
        )));
    }
    if doc.get_pages().is_empty() {
        return Err(PdfToolError::new(format!(
            "'{}' has no pages.",
            input_path.display()
        )));
    }
    Ok(())
}

/// Copies inherited attributes onto every page dictionary.
///
/// Merging and reordering reparent pages under a brand new page tree, which
/// drops whatever `Resources`/`MediaBox`/`CropBox`/`Rotate` lived on the old
/// intermediate nodes. Without this the output is a stack of blank,
/// wrongly-sized pages.
pub(crate) fn flatten_inherited_page_attributes(doc: &mut Document) {
    let page_ids: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    for page_id in page_ids {
        for key in INHERITABLE_PAGE_KEYS {
            let Some(value) = inherited_value(doc, page_id, key) else {
                continue;
            };
            if let Ok(page) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
                page.set(key.to_vec(), value);
            }
        }
    }
}

fn inherited_value(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let page = doc.get_dictionary(page_id).ok()?;
    if page.has(key) {
        return None;
    }

    let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
    // Malformed files can loop through /Parent; walking a page tree needs far
    // fewer than 64 hops.
    for _ in 0..64 {
        let parent_id = parent?;
        let node = doc.get_dictionary(parent_id).ok()?;
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
        parent = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::flatten_inherited_page_attributes;
    use lopdf::{Document, Object, dictionary};

    // Regression: merging a document whose MediaBox/Resources live on the
    // /Pages node used to produce blank, letter-sized pages.
    #[test]
    fn inherited_attributes_are_copied_onto_pages() {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id)],
                "Count" => 1,
                "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
                "Resources" => dictionary! { "Font" => dictionary! {} },
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);

        flatten_inherited_page_attributes(&mut doc);

        let page = doc.get_dictionary(page_id).unwrap();
        assert!(page.has(b"MediaBox"));
        assert!(page.has(b"Resources"));
    }
}
