use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, GrayImage, RgbImage};
use lopdf::{Document, Object, ObjectId, Stream};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::Path;

use crate::core::pdf::load_pdf_bytes;
use crate::types::{PdfToolError, Result};

#[derive(Debug, Clone, Copy)]
pub(crate) struct CompressionStats {
    pub(crate) original_size: u64,
    pub(crate) output_size: u64,
    pub(crate) fallback_to_original: bool,
    pub(crate) images_optimized: usize,
    pub(crate) level: u8,
}

#[derive(Debug, Clone, Copy)]
struct CompressionProfile {
    jpeg_quality: u8,
    max_dimension: u32,
    mask_max_dimension: u32,
    min_pixels: u32,
    min_savings_bytes: usize,
    /// Level 3 also drops accessibility tagging and XMP metadata.
    drop_tagging: bool,
}

fn compression_profile(level: u8) -> CompressionProfile {
    match level {
        1 => CompressionProfile {
            jpeg_quality: 72,
            max_dimension: 1600,
            mask_max_dimension: 1600,
            min_pixels: 40_000,
            min_savings_bytes: 512,
            drop_tagging: false,
        },
        3 => CompressionProfile {
            jpeg_quality: 32,
            max_dimension: 800,
            mask_max_dimension: 800,
            min_pixels: 4_000,
            min_savings_bytes: 128,
            drop_tagging: true,
        },
        _ => CompressionProfile {
            jpeg_quality: 55,
            max_dimension: 1200,
            mask_max_dimension: 1200,
            min_pixels: 15_000,
            min_savings_bytes: 256,
            drop_tagging: false,
        },
    }
}

fn normalized_level(level: u8) -> u8 {
    level.clamp(1, 3)
}

fn deflate_max(data: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(data).ok()?;
    encoder.finish().ok()
}

fn stream_has_filter(stream: &Stream, filter_name: &[u8]) -> bool {
    stream
        .filters()
        .map(|filters| filters.contains(&filter_name))
        .unwrap_or(false)
}

fn is_image_xobject(stream: &Stream) -> bool {
    stream
        .dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .map(|name| name == b"Image")
        .unwrap_or(false)
}

fn scaled_dimensions(width: u32, height: u32, max_dimension: u32) -> Option<(u32, u32)> {
    let longest = width.max(height);
    if longest <= max_dimension {
        return None;
    }
    let ratio = max_dimension as f32 / longest as f32;
    Some((
        ((width as f32 * ratio).round() as u32).max(1),
        ((height as f32 * ratio).round() as u32).max(1),
    ))
}

fn decode_raw_image_stream(stream: &Stream) -> Option<(DynamicImage, bool)> {
    let width = stream.dict.get(b"Width").and_then(Object::as_i64).ok()? as u32;
    let height = stream.dict.get(b"Height").and_then(Object::as_i64).ok()? as u32;
    if width == 0 || height == 0 {
        return None;
    }

    let bits = stream
        .dict
        .get(b"BitsPerComponent")
        .and_then(Object::as_i64)
        .unwrap_or(8);
    if bits != 8 {
        return None;
    }

    // A /Decode array remaps sample values; ignoring it would shift every pixel.
    if stream.dict.get(b"Decode").is_ok() {
        return None;
    }

    let color_space_obj = stream.dict.get(b"ColorSpace").ok();
    let color_name = match color_space_obj {
        Some(object) => {
            if let Ok(name) = object.as_name() {
                name.to_vec()
            } else if let Ok(array) = object.as_array() {
                array.first()?.as_name().ok()?.to_vec()
            } else {
                return None;
            }
        }
        None => b"DeviceRGB".to_vec(),
    };

    let raw = if stream_has_filter(stream, b"FlateDecode")
        || stream_has_filter(stream, b"LZWDecode")
        || stream_has_filter(stream, b"ASCII85Decode")
    {
        stream.decompressed_content().ok()?
    } else if stream.dict.get(b"Filter").is_err() {
        stream.content.clone()
    } else {
        return None;
    };

    let pixel_count = (width as usize).checked_mul(height as usize)?;
    if color_name.as_slice() == b"DeviceGray" {
        let needed = pixel_count;
        if raw.len() < needed {
            return None;
        }
        let img = GrayImage::from_raw(width, height, raw[..needed].to_vec())?;
        Some((DynamicImage::ImageLuma8(img), true))
    } else if color_name.as_slice() == b"DeviceCMYK" {
        let needed = pixel_count.checked_mul(4)?;
        if raw.len() < needed {
            return None;
        }
        let mut rgb = Vec::with_capacity(pixel_count * 3);
        for chunk in raw[..needed].chunks_exact(4) {
            let c = chunk[0] as f32 / 255.0;
            let m = chunk[1] as f32 / 255.0;
            let y = chunk[2] as f32 / 255.0;
            let k = chunk[3] as f32 / 255.0;
            let r = (255.0 * (1.0 - c) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
            let g = (255.0 * (1.0 - m) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
            let b = (255.0 * (1.0 - y) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
            rgb.extend_from_slice(&[r, g, b]);
        }
        let img = RgbImage::from_raw(width, height, rgb)?;
        Some((DynamicImage::ImageRgb8(img), false))
    } else if color_name.as_slice() == b"DeviceRGB" {
        let needed = pixel_count.checked_mul(3)?;
        if raw.len() < needed {
            return None;
        }
        let img = RgbImage::from_raw(width, height, raw[..needed].to_vec())?;
        Some((DynamicImage::ImageRgb8(img), false))
    } else {
        None
    }
}

fn decode_image_stream(stream: &Stream) -> Option<(DynamicImage, bool)> {
    // A 1-bit stencil mask must never become a JPEG.
    if stream
        .dict
        .get(b"ImageMask")
        .and_then(Object::as_bool)
        .unwrap_or(false)
    {
        return None;
    }

    // A colour-key /Mask array depends on exact pixel values.
    if stream
        .dict
        .get(b"Mask")
        .map(|mask| matches!(mask, Object::Array(_)))
        .unwrap_or(false)
    {
        return None;
    }

    if stream_has_filter(stream, b"DCTDecode") {
        let image = image::load_from_memory(&stream.content).ok()?;
        let is_gray = matches!(
            image.color(),
            image::ColorType::L8
                | image::ColorType::La8
                | image::ColorType::L16
                | image::ColorType::La16
        );
        return Some((image, is_gray));
    }

    decode_raw_image_stream(stream)
}

fn recompress_image_stream(stream: &mut Stream, profile: CompressionProfile) -> bool {
    if !is_image_xobject(stream) {
        return false;
    }

    let Some((mut image, is_gray)) = decode_image_stream(stream) else {
        return false;
    };
    let (orig_w, orig_h) = image.dimensions();
    if orig_w == 0 || orig_h == 0 {
        return false;
    }
    if orig_w.saturating_mul(orig_h) < profile.min_pixels {
        return false;
    }

    if let Some((new_w, new_h)) = scaled_dimensions(orig_w, orig_h, profile.max_dimension) {
        image = image.resize(new_w, new_h, FilterType::Triangle);
    }

    let normalized = if is_gray {
        DynamicImage::ImageLuma8(image.to_luma8())
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
    };

    let mut encoded = Vec::new();
    if JpegEncoder::new_with_quality(&mut encoded, profile.jpeg_quality)
        .encode_image(&normalized)
        .is_err()
        || encoded.is_empty()
    {
        return false;
    }
    if encoded.len().saturating_add(profile.min_savings_bytes) >= stream.content.len() {
        return false;
    }

    stream.dict.set("Filter", "DCTDecode");
    stream.dict.remove(b"DecodeParms");
    stream.dict.set("BitsPerComponent", 8);
    stream.dict.set("Width", normalized.width() as i64);
    stream.dict.set("Height", normalized.height() as i64);
    stream.dict.set(
        "ColorSpace",
        if is_gray { "DeviceGray" } else { "DeviceRGB" },
    );
    stream.set_content(encoded);
    true
}

/// Masks carry alpha, so they are only ever downsampled and re-deflated: JPEG
/// ringing on their hard edges shows up as halos in the rendered page.
fn downsample_mask_stream(stream: &mut Stream, max_dimension: u32) -> bool {
    if !is_image_xobject(stream) {
        return false;
    }
    let Some((image, _)) = decode_image_stream(stream) else {
        return false;
    };
    let (orig_w, orig_h) = image.dimensions();
    let Some((new_w, new_h)) = scaled_dimensions(orig_w, orig_h, max_dimension) else {
        return false;
    };

    let gray = image.resize(new_w, new_h, FilterType::Triangle).to_luma8();
    let Some(encoded) = deflate_max(gray.as_raw()) else {
        return false;
    };
    if encoded.len() >= stream.content.len() {
        return false;
    }

    stream.dict.set("Filter", "FlateDecode");
    stream.dict.remove(b"DecodeParms");
    stream.dict.set("BitsPerComponent", 8);
    stream.dict.set("ColorSpace", "DeviceGray");
    stream.dict.set("Width", new_w as i64);
    stream.dict.set("Height", new_h as i64);
    stream.set_content(encoded);
    true
}

/// Object ids used as a soft mask or stencil mask by another image.
fn mask_object_ids(doc: &Document) -> HashSet<ObjectId> {
    let mut ids = HashSet::new();
    for object in doc.objects.values() {
        let dict = match object {
            Object::Stream(stream) => &stream.dict,
            Object::Dictionary(dict) => dict,
            _ => continue,
        };
        for key in [b"SMask".as_slice(), b"Mask".as_slice()] {
            if let Ok(Object::Reference(id)) = dict.get(key) {
                ids.insert(*id);
            }
        }
    }
    ids
}

fn optimize_images(doc: &mut Document, profile: CompressionProfile) -> usize {
    let masks = mask_object_ids(doc);
    let mut optimized = 0usize;
    for (object_id, object) in doc.objects.iter_mut() {
        let Ok(stream) = object.as_stream_mut() else {
            continue;
        };
        let changed = if masks.contains(object_id) {
            downsample_mask_stream(stream, profile.mask_max_dimension)
        } else {
            recompress_image_stream(stream, profile)
        };
        if changed {
            optimized += 1;
        }
    }
    optimized
}

/// Re-deflates content and font streams at maximum effort. Producers usually
/// write these at the zlib default, which leaves a few percent on the table.
fn recompress_flate_streams(doc: &mut Document) {
    for object in doc.objects.values_mut() {
        let Ok(stream) = object.as_stream_mut() else {
            continue;
        };
        if is_image_xobject(stream) || stream.dict.has(b"DecodeParms") {
            continue;
        }
        let single_flate = stream
            .filters()
            .map(|filters| filters == [b"FlateDecode".as_slice()])
            .unwrap_or(false);
        if !single_flate {
            continue;
        }

        let Ok(raw) = stream.decompressed_content() else {
            continue;
        };
        let Some(encoded) = deflate_max(&raw) else {
            continue;
        };
        if encoded.len() < stream.content.len() {
            stream.set_content(encoded);
        }
    }
}

/// Drops the accessibility structure tree and XMP metadata. Text stays
/// selectable; only tagging and metadata are lost.
fn drop_tagging(doc: &mut Document) {
    let page_ids: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    for page_id in page_ids {
        if let Ok(page) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
            page.remove(b"StructParents");
        }
    }
    if let Ok(catalog) = doc.catalog_mut() {
        for key in [
            b"StructTreeRoot".as_slice(),
            b"MarkInfo".as_slice(),
            b"Metadata".as_slice(),
        ] {
            catalog.remove(key);
        }
    }
}

/// Keeps only what the trailer can still reach. `Document::prune_objects` keeps
/// anything referenced by any object, so a detached structure tree survives it.
fn retain_reachable(doc: &mut Document) {
    fn collect(object: &Object, out: &mut Vec<ObjectId>) {
        match object {
            Object::Reference(id) => out.push(*id),
            Object::Array(items) => items.iter().for_each(|item| collect(item, out)),
            Object::Dictionary(dict) => dict.iter().for_each(|(_, value)| collect(value, out)),
            Object::Stream(stream) => stream
                .dict
                .iter()
                .for_each(|(_, value)| collect(value, out)),
            _ => {}
        }
    }

    let mut queue = Vec::new();
    doc.trailer
        .iter()
        .for_each(|(_, value)| collect(value, &mut queue));

    let mut keep = HashSet::new();
    while let Some(id) = queue.pop() {
        if !keep.insert(id) {
            continue;
        }
        if let Ok(object) = doc.get_object(id) {
            collect(object, &mut queue);
        }
    }

    doc.objects.retain(|id, _| keep.contains(id));
}

pub(crate) fn compress_pdf(
    input_path: &Path,
    output_path: &Path,
    level: u8,
) -> Result<CompressionStats> {
    let level = normalized_level(level);
    let profile = compression_profile(level);
    let original_bytes = fs::read(input_path).map_err(|e| {
        PdfToolError::new(format!(
            "Failed to read input file '{}': {e}",
            input_path.display()
        ))
    })?;
    let original_size = original_bytes.len() as u64;

    let mut doc = load_pdf_bytes(&original_bytes, input_path)?;
    let images_optimized = optimize_images(&mut doc, profile);
    if profile.drop_tagging {
        drop_tagging(&mut doc);
    }
    retain_reachable(&mut doc);
    doc.compress();
    recompress_flate_streams(&mut doc);

    // lopdf 0.40's object/xref streams are rejected by many readers, so the
    // output keeps a traditional xref table.
    let mut compressed_bytes = Vec::new();
    doc.save_to(&mut compressed_bytes)
        .map_err(|e| PdfToolError::new(format!("Failed to compress file: {e}")))?;

    let compressed_size = compressed_bytes.len() as u64;
    if compressed_size >= original_size {
        fs::write(output_path, &original_bytes).map_err(|e| {
            PdfToolError::new(format!(
                "Failed to save output file '{}': {e}",
                output_path.display()
            ))
        })?;
        return Ok(CompressionStats {
            original_size,
            output_size: original_size,
            fallback_to_original: true,
            images_optimized,
            level,
        });
    }

    fs::write(output_path, &compressed_bytes).map_err(|e| {
        PdfToolError::new(format!(
            "Failed to save compressed output '{}': {e}",
            output_path.display()
        ))
    })?;
    Ok(CompressionStats {
        original_size,
        output_size: compressed_size,
        fallback_to_original: false,
        images_optimized,
        level,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        compression_profile, normalized_level, optimize_images, recompress_image_stream,
        retain_reachable, stream_has_filter,
    };
    use image::codecs::jpeg::JpegEncoder;
    use image::{DynamicImage, RgbImage};
    use lopdf::{Document, Object, Stream, dictionary};

    #[test]
    fn compression_level_is_clamped_to_supported_profiles() {
        assert_eq!(normalized_level(0), 1);
        assert_eq!(normalized_level(2), 2);
        assert_eq!(normalized_level(9), 3);
    }

    #[test]
    fn aggressive_profile_trades_quality_for_smaller_images() {
        let light = compression_profile(1);
        let balanced = compression_profile(2);
        let aggressive = compression_profile(3);

        assert!(light.jpeg_quality > balanced.jpeg_quality);
        assert!(balanced.jpeg_quality > aggressive.jpeg_quality);
        assert!(light.max_dimension > balanced.max_dimension);
        assert!(balanced.max_dimension > aggressive.max_dimension);
        assert!(light.min_pixels > balanced.min_pixels);
        assert!(balanced.min_pixels > aggressive.min_pixels);
        assert!(aggressive.drop_tagging && !balanced.drop_tagging);
    }

    fn jpeg_image_xobject(dim: u32) -> Vec<u8> {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(dim, dim, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        }));
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 95)
            .encode_image(&img)
            .unwrap();
        bytes
    }

    // Regression: images carrying a soft mask must still be recompressed.
    #[test]
    fn image_with_soft_mask_is_still_recompressed() {
        let mut stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 800i64,
                "Height" => 800i64,
                "BitsPerComponent" => 8i64,
                "ColorSpace" => "DeviceRGB",
                "Filter" => "DCTDecode",
                "SMask" => Object::Reference((99, 0)),
            },
            jpeg_image_xobject(800),
        );
        assert!(recompress_image_stream(&mut stream, compression_profile(3)));
        assert!(stream_has_filter(&stream, b"DCTDecode"));
    }

    // Regression: JPEG-recompressing a soft mask produced halos and banding.
    #[test]
    fn soft_masks_are_downsampled_but_never_jpeg_encoded() {
        let mut doc = Document::with_version("1.5");
        let mask_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 1600i64,
                "Height" => 1600i64,
                "BitsPerComponent" => 8i64,
                "ColorSpace" => "DeviceGray",
                "Filter" => "DCTDecode",
            },
            jpeg_image_xobject(1600),
        ));
        doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 800i64,
                "Height" => 800i64,
                "BitsPerComponent" => 8i64,
                "ColorSpace" => "DeviceRGB",
                "Filter" => "DCTDecode",
                "SMask" => Object::Reference(mask_id),
            },
            jpeg_image_xobject(800),
        ));

        let profile = compression_profile(3);
        assert_eq!(optimize_images(&mut doc, profile), 2);
        let mask = doc.get_object(mask_id).unwrap().as_stream().unwrap();
        assert!(stream_has_filter(mask, b"FlateDecode"));
        assert_eq!(
            mask.dict.get(b"Width").unwrap().as_i64().unwrap(),
            profile.max_dimension as i64
        );
    }

    #[test]
    fn detached_objects_are_dropped() {
        let mut doc = Document::with_version("1.5");
        // Two orphans referencing each other survive Document::prune_objects.
        let first = doc.new_object_id();
        let second = doc.add_object(dictionary! { "Peer" => first });
        doc.objects
            .insert(first, Object::Dictionary(dictionary! { "Peer" => second }));
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog" });
        doc.trailer.set("Root", catalog);

        retain_reachable(&mut doc);

        assert!(!doc.has_object(first) && !doc.has_object(second));
        assert!(doc.has_object(catalog));
    }
}
