use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::core::path::{has_docx_extension, has_pdf_extension};
use crate::core::pdf::load_pdf_file;
use crate::types::{PdfToolError, Result};

const DOCX_REL_TYPE_HEADER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const DOCX_REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DOCX_HEADER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const DOCX_VML_NS: &str = "urn:schemas-microsoft-com:vml";
const DOCX_OFFICE_NS: &str = "urn:schemas-microsoft-com:office:office";
const DOCX_WATERMARK_TARGET: &str = "header_watermark.xml";
const DOCX_WATERMARK_PART: &str = "/word/header_watermark.xml";
/// Word's stock WordArt-arch shape definition; `v:shape` below refers to it.
const DOCX_VML_SHAPETYPE: &str = r#"<v:shapetype id="_x0000_t136" coordsize="21600,21600" o:spt="136" adj="10800" path="m@7,l@8,m@5,21600l@6,21600e"><v:formulas><v:f eqn="sum #0 0 10800"/><v:f eqn="prod #0 2 1"/><v:f eqn="sum 21600 0 @1"/><v:f eqn="sum 0 0 @2"/><v:f eqn="sum 21600 0 @3"/><v:f eqn="if @0 @3 0"/><v:f eqn="if @0 21600 @1"/><v:f eqn="if @0 0 @2"/><v:f eqn="if @0 @4 21600"/><v:f eqn="mid @5 @6"/><v:f eqn="mid @8 @5"/><v:f eqn="mid @7 @8"/><v:f eqn="mid @6 @7"/><v:f eqn="sum @6 0 @5"/></v:formulas><v:path textpathok="t" o:connecttype="custom" o:connectlocs="@9,0;@10,10800;@11,21600;@12,10800" o:connectangles="270,180,90,0"/><v:textpath on="t" fitshape="t"/></v:shapetype>"#;

fn append_page_contents(doc: &mut Document, page_id: ObjectId, content: Vec<u8>) -> Result<()> {
    let page = doc
        .get_dictionary(page_id)
        .map_err(|e| PdfToolError::new(format!("Failed to read page dictionary: {e}")))?;
    let mut current_content_list: Vec<Object> = match page.get(b"Contents") {
        Ok(Object::Reference(id)) => vec![Object::Reference(*id)],
        Ok(Object::Array(arr)) => arr.clone(),
        _ => vec![],
    };

    let content_object_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content)));
    current_content_list.push(Object::Reference(content_object_id));

    let page_mut = doc
        .get_object_mut(page_id)
        .and_then(Object::as_dict_mut)
        .map_err(|e| PdfToolError::new(format!("Failed to update page contents: {e}")))?;
    page_mut.set("Contents", current_content_list);
    Ok(())
}

/// Registers `name -> resource_id` under `category` in a page's resource
/// dictionary, whether that dictionary is inline or behind a reference.
fn ensure_page_resource(
    doc: &mut Document,
    page_id: ObjectId,
    category: &str,
    name: &str,
    resource_id: ObjectId,
) -> Result<()> {
    let category_ref_id = {
        let resources = doc
            .get_or_create_resources(page_id)
            .map_err(|e| PdfToolError::new(format!("Failed to get page resources: {e}")))?
            .as_dict_mut()
            .map_err(|e| PdfToolError::new(format!("Invalid resources dictionary: {e}")))?;

        if !resources.has(category.as_bytes()) {
            resources.set(category, Dictionary::new());
        }
        match resources.get(category.as_bytes()) {
            Ok(Object::Reference(id)) => Some(*id),
            _ => None,
        }
    };

    let target = if let Some(id) = category_ref_id {
        doc.get_object_mut(id).and_then(Object::as_dict_mut)
    } else {
        doc.get_or_create_resources(page_id)
            .and_then(Object::as_dict_mut)
            .and_then(|resources| resources.get_mut(category.as_bytes()))
            .and_then(Object::as_dict_mut)
    };

    target
        .map_err(|e| PdfToolError::new(format!("Invalid {category} resource dictionary: {e}")))?
        .set(name, Object::Reference(resource_id));
    Ok(())
}

/// Page box in points, following `/Parent` for an inherited box and resolving a
/// box stored as an indirect reference.
fn page_dimensions(doc: &Document, page_id: ObjectId) -> (f32, f32) {
    const DEFAULT_SIZE: (f32, f32) = (595.0, 842.0);

    let mut node = Some(page_id);
    for _ in 0..64 {
        let Some(node_id) = node else { break };
        let Ok(dictionary) = doc.get_dictionary(node_id) else {
            break;
        };
        if let Ok(value) = dictionary.get(b"MediaBox") {
            let resolved = match value {
                Object::Reference(id) => doc.get_object(*id).ok(),
                other => Some(other),
            };
            if let Some(media_box) = resolved.and_then(|value| value.as_array().ok())
                && media_box.len() == 4
            {
                let x0 = media_box[0].as_float().unwrap_or(0.0);
                let y0 = media_box[1].as_float().unwrap_or(0.0);
                let x1 = media_box[2].as_float().unwrap_or(DEFAULT_SIZE.0);
                let y1 = media_box[3].as_float().unwrap_or(DEFAULT_SIZE.1);
                let width = (x1 - x0).abs();
                let height = (y1 - y0).abs();
                if width > 1.0 && height > 1.0 {
                    return (width, height);
                }
            }
            break;
        }
        node = dictionary.get(b"Parent").and_then(Object::as_reference).ok();
    }

    DEFAULT_SIZE
}

/// Font size and text width that make `text` span most of the page diagonal
/// without running off the edge.
///
/// ponytail: Helvetica capital widths average ~0.68em, so the width estimate is
/// approximate. Swap in the real AFM widths if exact placement matters.
fn fitted_watermark_metrics(text: &str, width: f32, height: f32) -> (f32, f32) {
    const AVERAGE_GLYPH_WIDTH: f32 = 0.68;

    let char_count = text.chars().count().max(1) as f32;
    let diagonal = (width * width + height * height).sqrt();
    let font_size = (diagonal * 0.8 / (char_count * AVERAGE_GLYPH_WIDTH)).clamp(8.0, 200.0);
    (font_size, font_size * AVERAGE_GLYPH_WIDTH * char_count)
}

fn apply_pdf_watermark(input_path: &Path, output_path: &Path, watermark_text: &str) -> Result<()> {
    let mut doc = load_pdf_file(input_path)?;
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    // Without a fill alpha the stamp paints over the text underneath.
    let alpha_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => 0.28,
        "CA" => 0.28,
    });

    let pages = doc.get_pages();
    for (_, page_id) in pages {
        ensure_page_resource(&mut doc, page_id, "Font", "FWM", font_id)?;
        ensure_page_resource(&mut doc, page_id, "ExtGState", "GSWM", alpha_id)?;

        let (width, height) = page_dimensions(&doc, page_id);
        let angle = (height / width).atan();
        let cos = angle.cos();
        let sin = angle.sin();
        let (font_size, text_width) = fitted_watermark_metrics(watermark_text, width, height);

        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new("gs", vec!["GSWM".into()]),
                Operation::new("g", vec![0.45.into()]),
                // Rotate about the page centre, then draw the text centred on it.
                Operation::new(
                    "cm",
                    vec![
                        cos.into(),
                        sin.into(),
                        (-sin).into(),
                        cos.into(),
                        (width / 2.0).into(),
                        (height / 2.0).into(),
                    ],
                ),
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["FWM".into(), font_size.into()]),
                Operation::new(
                    "Td",
                    vec![(-text_width / 2.0).into(), (-font_size * 0.35).into()],
                ),
                Operation::new("Tj", vec![Object::string_literal(watermark_text)]),
                Operation::new("ET", vec![]),
                Operation::new("Q", vec![]),
            ],
        };

        let encoded = content
            .encode()
            .map_err(|e| PdfToolError::new(format!("Failed to encode watermark content: {e}")))?;
        append_page_contents(&mut doc, page_id, encoded)?;
    }

    doc.compress();
    doc.save(output_path)
        .map_err(|e| PdfToolError::new(format!("Failed to save watermarked output: {e}")))?;
    Ok(())
}

fn read_zip_entries(path: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let file = fs::File::open(path)
        .map_err(|e| PdfToolError::new(format!("Failed to open DOCX '{}': {e}", path.display())))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| PdfToolError::new(format!("Invalid DOCX archive: {e}")))?;

    let mut entries = BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| PdfToolError::new(format!("Failed to read DOCX entry: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| {
            PdfToolError::new(format!("Failed to read DOCX entry '{}': {e}", entry.name()))
        })?;
        entries.insert(entry.name().to_string(), bytes);
    }

    Ok(entries)
}

fn write_zip_entries(path: &Path, entries: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    let file = fs::File::create(path).map_err(|e| {
        PdfToolError::new(format!(
            "Failed to create output DOCX '{}': {e}",
            path.display()
        ))
    })?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for (name, data) in entries {
        writer
            .start_file(name, options)
            .map_err(|e| PdfToolError::new(format!("Failed to write DOCX entry '{name}': {e}")))?;
        writer.write_all(data).map_err(|e| {
            PdfToolError::new(format!("Failed to write DOCX content for '{name}': {e}"))
        })?;
    }

    writer
        .finish()
        .map_err(|e| PdfToolError::new(format!("Failed to finalize DOCX: {e}")))?;
    Ok(())
}

fn read_xml_entry(entries: &BTreeMap<String, Vec<u8>>, path: &str) -> Result<String> {
    let bytes = entries
        .get(path)
        .ok_or_else(|| PdfToolError::new(format!("Missing DOCX entry: '{path}'")))?;
    String::from_utf8(bytes.clone())
        .map_err(|_| PdfToolError::new(format!("DOCX entry '{path}' is not valid UTF-8 XML")))
}

fn escape_xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The watermark itself: the same VML WordArt shape Word writes, so the text
/// sits diagonally behind the page content instead of reading as a page header.
fn build_docx_watermark_paragraph(text: &str) -> String {
    let escaped = escape_xml_text(text);
    format!(
        r##"<w:p><w:r><w:pict>{DOCX_VML_SHAPETYPE}<v:shape id="MultusWatermark" type="#_x0000_t136" style="position:absolute;margin-left:0;margin-top:0;width:460pt;height:115pt;rotation:315;z-index:-251658752;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" fillcolor="#c8c8c8" stroked="f"><v:fill opacity=".5"/><v:textpath style="font-family:&quot;Calibri&quot;;font-size:1pt" string="{escaped}"/></v:shape></w:pict></w:r></w:p>"##
    )
}

fn build_docx_watermark_header_xml(paragraph: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="{DOCX_VML_NS}" xmlns:o="{DOCX_OFFICE_NS}">{paragraph}</w:hdr>"#
    )
}

/// Adds the watermark to a header part that already exists, keeping whatever
/// the document already showed there.
fn append_paragraph_to_header(header_xml: &mut String, paragraph: &str) -> Result<()> {
    for (prefix, namespace) in [("v", DOCX_VML_NS), ("o", DOCX_OFFICE_NS)] {
        if header_xml.contains(&format!(r#"xmlns:{prefix}=""#)) {
            continue;
        }
        let Some(start) = header_xml.find("<w:hdr") else {
            return Err(PdfToolError::new(
                "Invalid header part: missing <w:hdr> root.",
            ));
        };
        let Some(end_rel) = header_xml[start..].find('>') else {
            return Err(PdfToolError::new(
                "Invalid header part: malformed <w:hdr> root.",
            ));
        };
        header_xml.insert_str(start + end_rel, &format!(r#" xmlns:{prefix}="{namespace}""#));
    }

    let Some(pos) = header_xml.rfind("</w:hdr>") else {
        return Err(PdfToolError::new(
            "Invalid header part: missing </w:hdr>.",
        ));
    };
    header_xml.insert_str(pos, paragraph);
    Ok(())
}

fn ensure_docx_content_type_override(
    content_types_xml: &mut String,
    part_name: &str,
) -> Result<()> {
    if content_types_xml.contains(part_name) {
        return Ok(());
    }

    let override_entry =
        format!(r#"<Override PartName="{part_name}" ContentType="{DOCX_HEADER_CONTENT_TYPE}"/>"#);
    if let Some(pos) = content_types_xml.find("</Types>") {
        content_types_xml.insert_str(pos, &override_entry);
        Ok(())
    } else {
        Err(PdfToolError::new(
            "Invalid [Content_Types].xml: missing </Types>.",
        ))
    }
}

fn extract_xml_attr(tag: &str, attr_name: &str) -> Option<String> {
    let needle = format!(r#"{attr_name}=""#);
    let start = tag.find(&needle)?;
    let rest = &tag[start + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn ensure_docx_header_relationship(rels_xml: &mut String, target: &str) -> Result<String> {
    let mut cursor = 0usize;
    while let Some(rel_start_rel) = rels_xml[cursor..].find("<Relationship") {
        let rel_start = cursor + rel_start_rel;
        let Some(rel_end_rel) = rels_xml[rel_start..].find('>') else {
            break;
        };
        let rel_end = rel_start + rel_end_rel + 1;
        let tag = &rels_xml[rel_start..rel_end];
        if tag.contains(&format!(r#"Target="{target}""#))
            && tag.contains(DOCX_REL_TYPE_HEADER)
            && let Some(existing_id) = extract_xml_attr(tag, "Id")
        {
            return Ok(existing_id);
        }
        cursor = rel_end;
    }

    let mut max_id = 0u32;
    let mut search = 0usize;
    while let Some(idx_rel) = rels_xml[search..].find(r#"Id="rId"#) {
        let start = search + idx_rel + r#"Id="rId"#.len();
        let digits = rels_xml[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>();
        if let Ok(num) = digits.parse::<u32>()
            && num > max_id
        {
            max_id = num;
        }
        search = start;
    }
    let new_id = format!("rId{}", max_id + 1);
    let relationship =
        format!(r#"<Relationship Id="{new_id}" Type="{DOCX_REL_TYPE_HEADER}" Target="{target}"/>"#);

    if let Some(pos) = rels_xml.find("</Relationships>") {
        rels_xml.insert_str(pos, &relationship);
        Ok(new_id)
    } else {
        Err(PdfToolError::new(
            "Invalid document.xml.rels: missing </Relationships>.",
        ))
    }
}

fn ensure_docx_relationship_namespace(document_xml: &mut String) -> Result<()> {
    if document_xml.contains(r#"xmlns:r=""#) {
        return Ok(());
    }

    let Some(start) = document_xml.find("<w:document") else {
        return Err(PdfToolError::new(
            "Invalid word/document.xml: missing <w:document> root.",
        ));
    };
    let Some(end_rel) = document_xml[start..].find('>') else {
        return Err(PdfToolError::new(
            "Invalid word/document.xml: malformed <w:document> root.",
        ));
    };
    let insert_at = start + end_rel;
    let xmlns = format!(r#" xmlns:r="{DOCX_REL_NS}""#);
    document_xml.insert_str(insert_at, &xmlns);
    Ok(())
}

fn upsert_docx_default_header_reference(document_xml: &mut String, rel_id: &str) -> Result<()> {
    let replacement = format!(r#"<w:headerReference w:type="default" r:id="{rel_id}"/>"#);

    let mut replaced_any = false;
    let mut replaced_xml = String::with_capacity(document_xml.len() + 64);
    let mut cursor = 0usize;
    while let Some(start_rel) = document_xml[cursor..].find("<w:headerReference") {
        let start = cursor + start_rel;
        replaced_xml.push_str(&document_xml[cursor..start]);

        let Some(end_rel) = document_xml[start..].find("/>") else {
            break;
        };
        let end = start + end_rel + 2;
        let tag = &document_xml[start..end];
        if tag.contains(r#"w:type="default""#) {
            replaced_xml.push_str(&replacement);
            replaced_any = true;
        } else {
            replaced_xml.push_str(tag);
        }
        cursor = end;
    }
    replaced_xml.push_str(&document_xml[cursor..]);

    if replaced_any {
        *document_xml = replaced_xml;
        return Ok(());
    }

    let mut inserted_any = false;
    let mut inserted_xml = String::with_capacity(document_xml.len() + 128);
    let mut pos = 0usize;
    while let Some(sect_rel) = document_xml[pos..].find("<w:sectPr") {
        let start = pos + sect_rel;
        inserted_xml.push_str(&document_xml[pos..start]);
        let Some(close_rel) = document_xml[start..].find('>') else {
            break;
        };
        let end = start + close_rel + 1;
        inserted_xml.push_str(&document_xml[start..end]);
        inserted_xml.push_str(&replacement);
        inserted_any = true;
        pos = end;
    }
    inserted_xml.push_str(&document_xml[pos..]);

    if inserted_any {
        *document_xml = inserted_xml;
        return Ok(());
    }

    let fallback = format!("<w:sectPr>{replacement}</w:sectPr>");
    if let Some(body_end) = document_xml.find("</w:body>") {
        document_xml.insert_str(body_end, &fallback);
        return Ok(());
    }

    Err(PdfToolError::new(
        "Invalid word/document.xml: failed to locate section properties.",
    ))
}

/// Header part the document already shows on every page, if any.
fn existing_default_header_part(document_xml: &str, rels_xml: &str) -> Option<String> {
    let mut cursor = 0usize;
    let rel_id = loop {
        let start = cursor + document_xml[cursor..].find("<w:headerReference")?;
        let end = start + document_xml[start..].find("/>")? + 2;
        let tag = &document_xml[start..end];
        if tag.contains(r#"w:type="default""#)
            && let Some(id) = extract_xml_attr(tag, "r:id")
        {
            break id;
        }
        cursor = end;
    };

    let mut cursor = 0usize;
    while let Some(offset) = rels_xml[cursor..].find("<Relationship") {
        let start = cursor + offset;
        let end = start + rels_xml[start..].find('>')? + 1;
        let tag = &rels_xml[start..end];
        if extract_xml_attr(tag, "Id").as_deref() == Some(rel_id.as_str())
            && tag.contains(DOCX_REL_TYPE_HEADER)
        {
            return extract_xml_attr(tag, "Target").map(|target| format!("word/{target}"));
        }
        cursor = end;
    }
    None
}

fn apply_docx_watermark(input_path: &Path, output_path: &Path, watermark_text: &str) -> Result<()> {
    let mut entries = read_zip_entries(input_path)?;

    let mut content_types_xml = read_xml_entry(&entries, "[Content_Types].xml")?;
    let mut rels_xml = read_xml_entry(&entries, "word/_rels/document.xml.rels")?;
    let mut document_xml = read_xml_entry(&entries, "word/document.xml")?;
    ensure_docx_relationship_namespace(&mut document_xml)?;

    let paragraph = build_docx_watermark_paragraph(watermark_text);
    match existing_default_header_part(&document_xml, &rels_xml) {
        // Reuse the header already on the page; replacing it would drop
        // whatever the document put there.
        Some(part) => {
            let mut header_xml = read_xml_entry(&entries, &part)?;
            append_paragraph_to_header(&mut header_xml, &paragraph)?;
            entries.insert(part, header_xml.into_bytes());
        }
        None => {
            let rel_id = ensure_docx_header_relationship(&mut rels_xml, DOCX_WATERMARK_TARGET)?;
            ensure_docx_content_type_override(&mut content_types_xml, DOCX_WATERMARK_PART)?;
            upsert_docx_default_header_reference(&mut document_xml, &rel_id)?;
            entries.insert(
                format!("word/{DOCX_WATERMARK_TARGET}"),
                build_docx_watermark_header_xml(&paragraph).into_bytes(),
            );
            entries.insert(
                "[Content_Types].xml".to_string(),
                content_types_xml.into_bytes(),
            );
            entries.insert(
                "word/_rels/document.xml.rels".to_string(),
                rels_xml.into_bytes(),
            );
        }
    }

    entries.insert("word/document.xml".to_string(), document_xml.into_bytes());
    write_zip_entries(output_path, &entries)?;
    Ok(())
}

pub(crate) fn apply_watermark(
    input_path: &Path,
    output_path: &Path,
    watermark_text: &str,
) -> Result<()> {
    if has_pdf_extension(input_path) {
        apply_pdf_watermark(input_path, output_path, watermark_text)
    } else if has_docx_extension(input_path) {
        apply_docx_watermark(input_path, output_path, watermark_text)
    } else {
        Err(PdfToolError::new(
            "Watermark currently supports only file types handled by this command.",
        ))
    }
}
