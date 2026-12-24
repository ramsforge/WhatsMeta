use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};

use crate::containers::hex_preview;
use crate::models::{ChunkCategory, ContainerChunk, ContainerReport};

const STRIPPABLE_ELEMENTS: &[&str] = &[
    "metadata",
    "title",
    "desc",
    "rdf:RDF",
    "sodipodi:namedview",
    "inkscape:path-effect",
];

fn is_strippable_element(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    STRIPPABLE_ELEMENTS.iter().any(|&s| s.eq_ignore_ascii_case(name))
        || lower.starts_with("rdf:")
        || lower.starts_with("dc:")
        || lower.starts_with("cc:")
        || lower.starts_with("xmp")
        || lower.starts_with("sodipodi:")
}

fn is_strippable_attr(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.starts_with("inkscape:")
        || lower.starts_with("sodipodi:")
        || lower.starts_with("xmlns:inkscape")
        || lower.starts_with("xmlns:sodipodi")
        || lower.starts_with("xmlns:dc")
        || lower.starts_with("xmlns:cc")
        || lower.starts_with("xmlns:rdf")
        || lower.starts_with("xmlns:xap")
        || lower.starts_with("xmlns:xmp")
}

pub fn inspect(data: &[u8]) -> ContainerReport {
    let mut reader = Reader::from_reader(data);
    reader.config_mut().trim_text(false);

    let mut chunks = Vec::new();
    let mut anomalies = Vec::new();
    let mut buf = Vec::new();
    let mut capture_depth: usize = 0;
    let mut current_tag = String::new();
    let mut current_text = String::new();
    let mut current_offset = 0u64;

    loop {
        let pos = reader.buffer_position();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if capture_depth == 0 && is_strippable_element(&name) {
                    capture_depth = 1;
                    current_tag = name.clone();
                    current_text.clear();
                    current_offset = pos;
                } else if capture_depth > 0 {
                    capture_depth += 1;
                }
                for attr in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                    if is_strippable_attr(&k) {
                        let v = String::from_utf8_lossy(&attr.value).to_string();
                        chunks.push(ContainerChunk {
                            index: chunks.len(),
                            id: format!("attr:{k}"),
                            category: ChunkCategory::Metadata,
                            offset: pos,
                            length: (k.len() + v.len()) as u64,
                            summary: format!("SVG Editor Attribute ({k})"),
                            text_preview: Some(v),
                            raw_preview_hex: String::new(),
                            removable: true,
                        });
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if capture_depth == 0 && is_strippable_element(&name) {
                    chunks.push(ContainerChunk {
                        index: chunks.len(),
                        id: name.clone(),
                        category: ChunkCategory::Metadata,
                        offset: pos,
                        length: name.len() as u64,
                        summary: format!("SVG Metadata Element <{name}/>"),
                        text_preview: None,
                        raw_preview_hex: String::new(),
                        removable: true,
                    });
                }
            }
            Ok(Event::Text(e)) if capture_depth > 0 => {
                if let Ok(t) = e.unescape() {
                    current_text.push_str(t.trim());
                    current_text.push(' ');
                }
            }
            Ok(Event::End(_)) => {
                if capture_depth > 0 {
                    capture_depth -= 1;
                    if capture_depth == 0 {
                        let trimmed = current_text.trim().to_string();
                        chunks.push(ContainerChunk {
                            index: chunks.len(),
                            id: current_tag.clone(),
                            category: ChunkCategory::Metadata,
                            offset: current_offset,
                            length: pos.saturating_sub(current_offset).max(1),
                            summary: format!("SVG Element <{current_tag}>"),
                            text_preview: if trimmed.is_empty() { None } else { Some(trimmed) },
                            raw_preview_hex: String::new(),
                            removable: true,
                        });
                    }
                }
            }
            Ok(Event::Comment(e)) => {
                let txt = String::from_utf8_lossy(e.as_ref()).trim().to_string();
                chunks.push(ContainerChunk {
                    index: chunks.len(),
                    id: "XML_COMMENT".to_string(),
                    category: ChunkCategory::Metadata,
                    offset: pos,
                    length: e.len() as u64,
                    summary: "XML Comment".to_string(),
                    text_preview: Some(txt.clone()),
                    raw_preview_hex: hex_preview(e.as_ref(), 24),
                    removable: true,
                });
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                anomalies.push(format!("SVG XML parse warning: {e}"));
                break;
            }
            _ => {}
        }
        buf.clear();
    }

    ContainerReport {
        format: "SVG".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes: None,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

pub fn strip_lossless(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = Reader::from_reader(data);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Vec::new());
    let mut buf = Vec::new();
    let mut skip_depth: usize = 0;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if skip_depth > 0 {
                    skip_depth += 1;
                } else if is_strippable_element(&name) {
                    skip_depth = 1;
                } else {
                    let mut elem = BytesStart::new(name);
                    for attr in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                        if !is_strippable_attr(&k) {
                            elem.push_attribute(attr);
                        }
                    }
                    writer
                        .write_event(Event::Start(elem))
                        .map_err(|err| format!("SVG write error: {err}"))?;
                }
            }
            Ok(Event::Empty(e)) => {
                if skip_depth == 0 {
                    let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    if !is_strippable_element(&name) {
                        let mut elem = BytesStart::new(name);
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                            if !is_strippable_attr(&k) {
                                elem.push_attribute(attr);
                            }
                        }
                        writer
                            .write_event(Event::Empty(elem))
                            .map_err(|err| format!("SVG write error: {err}"))?;
                    }
                }
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                } else {
                    writer
                        .write_event(Event::End(e))
                        .map_err(|err| format!("SVG write error: {err}"))?;
                }
            }
            Ok(Event::Comment(_)) => {
                // Always drop comments
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                if skip_depth == 0 {
                    writer
                        .write_event(ev)
                        .map_err(|err| format!("SVG write error: {err}"))?;
                }
            }
            Err(e) => return Err(format!("Failed parsing SVG: {e}")),
        }
        buf.clear();
    }

    Ok(writer.into_inner())
}
