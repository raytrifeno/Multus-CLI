use lopdf::{Dictionary, Document, Object, Stream, dictionary};
use std::path::{Path, PathBuf};

use crate::core::image::flatten_onto_white;
use crate::types::{PdfToolError, Result};

/// Longest page edge, in points. A 4000px photo mapped 1px-to-1pt would
/// otherwise become a 55-inch page.
const MAX_PAGE_EDGE: f32 = 842.0;

/// Builds the image XObject for `image_path`.
///
/// `lopdf::xobject::image` drops the alpha channel without compositing, so
/// anything transparent lands on black. Decode those ourselves and flatten
/// onto white; everything else (notably JPEG, which is embedded as-is) goes
/// through lopdf untouched.
fn image_xobject(image_path: &Path) -> Result<Stream> {
    let read_error = |e: &dyn std::fmt::Display| {
        PdfToolError::new(format!(
            "Failed to read image '{}': {e}",
            image_path.display()
        ))
    };

    let image = image::open(image_path).map_err(|e| read_error(&e))?;
    if !image.color().has_alpha() {
        return lopdf::xobject::image(image_path).map_err(|e| read_error(&e));
    }

    let flattened = flatten_onto_white(&image);
    let (width, height) = (flattened.width(), flattened.height());
    let mut stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => width as i64,
            "Height" => height as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8i64,
        },
        flattened.into_raw(),
    );
    let _ = stream.compress();
    Ok(stream)
}

/// Page size in points for an image of `width` x `height` pixels: its natural
/// 72 dpi size, scaled down to fit a page if that would be oversized.
fn page_size(width: i64, height: i64) -> (f32, f32) {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (MAX_PAGE_EDGE / width.max(height)).min(1.0);
    ((width * scale).max(1.0), (height * scale).max(1.0))
}

pub(crate) fn images_to_pdf(image_paths: &[PathBuf], output_path: &Path) -> Result<()> {
    if image_paths.is_empty() {
        return Err(PdfToolError::new("No image files provided."));
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut page_kids: Vec<Object> = Vec::new();

    for image_path in image_paths {
        let image_stream = image_xobject(image_path)?;

        let dimension = |key: &[u8]| -> Result<i64> {
            image_stream
                .dict
                .get(key)
                .and_then(Object::as_i64)
                .map_err(|e| {
                    PdfToolError::new(format!(
                        "Failed to detect size for '{}': {e}",
                        image_path.display()
                    ))
                })
        };
        let (page_width, page_height) = page_size(dimension(b"Width")?, dimension(b"Height")?);

        let content_id = doc.add_object(Stream::new(Dictionary::new(), Vec::new()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![
                0.into(),
                0.into(),
                Object::Real(page_width),
                Object::Real(page_height),
            ],
        });
        doc.insert_image(page_id, image_stream, (0.0, 0.0), (page_width, page_height))
            .map_err(|e| {
                PdfToolError::new(format!(
                    "Failed to place image on page for '{}': {e}",
                    image_path.display()
                ))
            })?;

        page_kids.push(page_id.into());
    }

    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => page_kids,
        "Count" => image_paths.len() as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    doc.renumber_objects();
    doc.compress();
    doc.save(output_path)
        .map_err(|e| PdfToolError::new(format!("Failed to save output file: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{MAX_PAGE_EDGE, page_size};

    #[test]
    fn oversized_images_are_scaled_to_a_page_and_keep_their_aspect_ratio() {
        let (width, height) = page_size(4000, 3000);

        assert!((width - MAX_PAGE_EDGE).abs() < 0.01);
        assert!((width / height - 4.0 / 3.0).abs() < 0.01);
    }

    #[test]
    fn small_images_keep_their_natural_size() {
        assert_eq!(page_size(320, 200), (320.0, 200.0));
    }
}
