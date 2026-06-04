use lopdf::Document;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

use crate::types::{PdfToolError, Result};

pub(crate) fn split_pdf(
    input_path: &Path,
    input_pdf_bytes: &[u8],
    groups: &[Vec<u32>],
    output_dir: &Path,
) -> Result<usize> {
    let stem = input_path
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("output");

    let mut written = 0usize;
    for group in groups {
        if group.is_empty() {
            continue;
        }

        let mut doc = Document::load_mem(input_pdf_bytes).map_err(|_| {
            PdfToolError::new(format!(
                "Failed to read document: '{}'",
                input_path.display()
            ))
        })?;
        let selected: HashSet<u32> = group.iter().copied().collect();

        let existing_pages = doc.get_pages();
        let to_delete: Vec<u32> = existing_pages
            .keys()
            .copied()
            .filter(|page| !selected.contains(page))
            .collect();
        if !to_delete.is_empty() {
            doc.delete_pages(&to_delete);
        }

        doc.prune_objects();
        doc.renumber_objects();
        doc.adjust_zero_pages();
        doc.compress();

        let label = if group.len() == 1 {
            group[0].to_string()
        } else {
            format!("{}-{}", group[0], group[group.len() - 1])
        };
        let output_path = output_dir.join(format!("{stem}_page_{label}.pdf"));
        doc.save(&output_path).map_err(|e| {
            PdfToolError::new(format!(
                "Failed to save split output '{}': {e}",
                output_path.display()
            ))
        })?;
        written += 1;
    }

    Ok(written)
}

#[cfg(test)]
mod tests {
    use lopdf::{Document, Object, Stream, dictionary};

    // Regression: deleting pages must also prune the resources only those pages
    // referenced, otherwise every split output keeps the whole document's
    // images/fonts and stays nearly as large as the original.
    #[test]
    fn pruning_drops_objects_orphaned_by_page_deletion() {
        let mut doc = Document::with_version("1.5");

        // A stream that only page 2 references.
        let orphan_id = doc.add_object(Stream::new(dictionary! {}, b"orphan".to_vec()));
        let pages_id = doc.new_object_id();
        let page1 = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
        });
        let page2 = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
            "Extra" => Object::Reference(orphan_id),
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page1), Object::Reference(page2)],
                "Count" => 2,
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);

        // Delete page 2 and prune.
        doc.delete_pages(&[2]);
        doc.prune_objects();

        assert!(!doc.has_object(orphan_id));
        assert_eq!(doc.get_pages().len(), 1);
    }
}
