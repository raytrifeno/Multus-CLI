use image::{DynamicImage, ImageFormat, RgbImage};
use std::fs;
use std::path::Path;

use crate::types::{PdfToolError, Result};

/// Composites an image over white and drops the alpha channel.
///
/// Dropping alpha without compositing leaves whatever colour sat under a
/// transparent pixel, which for most exported PNGs is black: a logo with a
/// transparent background comes out on a black rectangle.
pub(crate) fn flatten_onto_white(image: &DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }

    let source = image.to_rgba8();
    let mut flattened = RgbImage::new(source.width(), source.height());
    for (target, pixel) in flattened.pixels_mut().zip(source.pixels()) {
        let alpha = u32::from(pixel[3]);
        let blend = |channel: u8| {
            ((u32::from(channel) * alpha + 255 * (255 - alpha)) / 255).min(255) as u8
        };
        *target = image::Rgb([blend(pixel[0]), blend(pixel[1]), blend(pixel[2])]);
    }
    flattened
}

pub(crate) fn convert_image_format(
    input_path: &Path,
    output_path: &Path,
    target_format: &str,
) -> Result<()> {
    if input_path == output_path {
        return Err(PdfToolError::new(
            "Output path must be different from input path.",
        ));
    }

    let img = image::open(input_path).map_err(|e| {
        PdfToolError::new(format!(
            "Failed to open image '{}': {e}",
            input_path.display()
        ))
    })?;

    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            PdfToolError::new(format!(
                "Failed to create output directory '{}': {e}",
                parent.display()
            ))
        })?;
    }

    match target_format {
        "png" => img
            .save_with_format(output_path, ImageFormat::Png)
            .map_err(|e| PdfToolError::new(format!("Failed to save PNG output: {e}")))?,
        "jpg" => {
            // JPEG has no alpha channel.
            DynamicImage::ImageRgb8(flatten_onto_white(&img))
                .save_with_format(output_path, ImageFormat::Jpeg)
                .map_err(|e| PdfToolError::new(format!("Failed to save JPG output: {e}")))?;
        }
        _ => {
            return Err(PdfToolError::new(format!(
                "Unsupported target image format: '{target_format}'."
            )));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::flatten_onto_white;
    use image::{DynamicImage, RgbaImage};

    // Regression: transparent pixels used to keep their stored colour (black)
    // instead of picking up the page background.
    #[test]
    fn transparent_pixels_become_white() {
        let mut source = RgbaImage::new(2, 1);
        source.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        source.put_pixel(1, 0, image::Rgba([10, 20, 30, 255]));

        let flattened = flatten_onto_white(&DynamicImage::ImageRgba8(source));

        assert_eq!(flattened.get_pixel(0, 0).0, [255, 255, 255]);
        assert_eq!(flattened.get_pixel(1, 0).0, [10, 20, 30]);
    }
}
