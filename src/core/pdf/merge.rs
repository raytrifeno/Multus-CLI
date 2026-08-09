use lopdf::{Bookmark, Document, Object, ObjectId, dictionary};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::core::pdf::{flatten_inherited_page_attributes, load_pdf_file};
use crate::types::{PdfToolError, Result};

pub(crate) fn merge_documents(mut docs: Vec<(Option<String>, Document)>) -> Result<Document> {
    if docs.is_empty() {
        return Err(PdfToolError::new("No input files to merge."));
    }

    // Page order comes from each document's page tree, not from object ids:
    // nothing guarantees page objects are numbered in reading order.
    let mut pages: Vec<(ObjectId, Object)> = Vec::new();
    let mut merged = Document::with_version("1.5");
    let pages_id = merged.new_object_id();
    // Start past the reserved page-tree id so renumbering cannot overwrite it.
    let mut max_id = pages_id.0 + 1;

    for (label, doc) in &mut docs {
        // Must happen before reparenting, while the original page tree is intact.
        flatten_inherited_page_attributes(doc);
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        let mut first_page = true;
        for (_, object_id) in doc.get_pages() {
            if first_page {
                if let Some(title) = label.as_ref() {
                    let bookmark = Bookmark::new(title.clone(), [0.0, 0.0, 0.0], 0, object_id);
                    merged.add_bookmark(bookmark, None);
                }
                first_page = false;
            }

            let mut page = doc
                .get_dictionary(object_id)
                .map_err(|e| {
                    PdfToolError::new(format!("Failed to read page object while merging: {e}"))
                })?
                .clone();
            page.set("Parent", pages_id);
            pages.push((object_id, Object::Dictionary(page)));
        }

        for (object_id, object) in &doc.objects {
            // The old catalogs, page trees and outlines are replaced wholesale.
            match object.type_name().unwrap_or(b"") {
                b"Catalog" | b"Pages" | b"Page" | b"Outlines" | b"Outline" => {}
                _ => {
                    merged.objects.insert(*object_id, object.clone());
                }
            }
        }
    }

    if pages.is_empty() {
        return Err(PdfToolError::new("No pages found in the input files."));
    }

    let kids: Vec<Object> = pages.iter().map(|(id, _)| Object::Reference(*id)).collect();
    let page_count = pages.len() as u32;
    for (object_id, page) in pages {
        merged.objects.insert(object_id, page);
    }

    merged.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_count,
        }),
    );
    // The sources' ids were copied in directly, so the allocator has to catch up.
    merged.max_id = max_id;
    let catalog_id = merged.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    merged.trailer.set("Root", catalog_id);

    merged.renumber_objects();
    merged.adjust_zero_pages();
    if let Some(outline_id) = merged.build_outline()
        && let Ok(catalog) = merged.catalog_mut()
    {
        catalog.set("Outlines", Object::Reference(outline_id));
    }
    merged.prune_objects();
    merged.renumber_objects();
    merged.compress();
    Ok(merged)
}

pub(crate) fn merge_pdfs(input_paths: &[PathBuf], output_path: &Path) -> Result<()> {
    let mut docs = Vec::new();
    for path in input_paths {
        let doc = load_pdf_file(path)?;
        let title = path
            .file_stem()
            .and_then(OsStr::to_str)
            .map(|stem| stem.to_string())
            .unwrap_or_else(|| path.display().to_string());
        docs.push((Some(title), doc));
    }

    let mut merged = merge_documents(docs)?;
    merged
        .save(output_path)
        .map_err(|e| PdfToolError::new(format!("Failed to save merged output: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::merge_documents;
    use lopdf::{Document, Object, dictionary};

    fn document_with_pages(labels: &[&str], page_ids_descending: bool) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        // Reserve the ids up front so page objects can be numbered against
        // reading order, mimicking real-world producers.
        let mut reserved: Vec<_> = labels.iter().map(|_| doc.new_object_id()).collect();
        if page_ids_descending {
            reserved.reverse();
        }

        let mut kids = Vec::new();
        for (label, page_id) in labels.iter().zip(reserved) {
            let content = doc.add_object(lopdf::Stream::new(
                dictionary! {},
                format!("({label}) Tj").into_bytes(),
            ));
            doc.objects.insert(
                page_id,
                Object::Dictionary(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "Contents" => content,
                }),
            );
            kids.push(Object::Reference(page_id));
        }

        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids.clone(),
                "Count" => labels.len() as u32,
                "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        doc
    }

    fn page_labels(doc: &Document) -> Vec<String> {
        doc.get_pages()
            .values()
            .map(|page_id| String::from_utf8_lossy(&doc.get_page_content(*page_id).unwrap()).into())
            .collect()
    }

    // Regression: pages used to be ordered by object id, so a document whose
    // page objects are numbered backwards came out reversed.
    #[test]
    fn merge_keeps_reading_order_when_page_ids_are_descending() {
        let doc = document_with_pages(&["A", "B", "C"], true);
        let merged = merge_documents(vec![(None, doc)]).unwrap();

        assert_eq!(page_labels(&merged), vec!["(A) Tj", "(B) Tj", "(C) Tj"]);
    }

    // Regression: MediaBox declared on the /Pages node used to be dropped,
    // leaving every merged page blank and letter-sized.
    #[test]
    fn merge_preserves_inherited_media_box() {
        let merged = merge_documents(vec![
            (None, document_with_pages(&["A"], false)),
            (None, document_with_pages(&["B"], false)),
        ])
        .unwrap();

        assert_eq!(page_labels(&merged), vec!["(A) Tj", "(B) Tj"]);
        for page_id in merged.get_pages().values() {
            assert!(merged.get_dictionary(*page_id).unwrap().has(b"MediaBox"));
        }
    }
}
