//! Marks are appended as an incremental update, so the source bytes are carried verbatim.

use super::cards::Copier;
use super::embed::EmbeddedFont;
use super::font::NoteFont;
use super::place::{PageDraw, PdfDraw, HAIRLINE_PT, NOTE_BORDER};
use crate::error::CoreError;
use crate::marks::Nib;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream, StringFormat};
use pdfium_render::prelude::{PdfColor, PdfRect};
use std::collections::HashMap;
use std::path::Path;

const LAYER_NAME: &str = "Underscore annotations";
const CONFIG_NAME: &str = "Underscore";
const OC_VERSION: f32 = 1.5;
const FONT_KEY: &str = "note";
const PRINTED_KEY: &str = "printed";

pub(super) fn lopdf_err(e: lopdf::Error) -> CoreError {
    CoreError::Pdf(format!("PDF write error: {e}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GraphicsState {
    fill_alpha: u8,
    stroke_alpha: u8,
    multiply: bool,
}

impl GraphicsState {
    fn of(draw: &PdfDraw) -> Self {
        match draw {
            PdfDraw::Highlight { fill, .. } => Self {
                fill_alpha: fill.alpha(),
                stroke_alpha: 255,
                multiply: true,
            },
            PdfDraw::Freeform { stroke, .. } => Self {
                fill_alpha: 255,
                stroke_alpha: stroke.alpha(),
                multiply: true,
            },
            PdfDraw::NoteCard { fill, .. } => Self {
                fill_alpha: fill.alpha(),
                stroke_alpha: NOTE_BORDER.alpha(),
                multiply: false,
            },
            PdfDraw::NoteText { fill, .. } => Self {
                fill_alpha: fill.alpha(),
                stroke_alpha: 255,
                multiply: false,
            },
            PdfDraw::PrintedNote { .. } => Self {
                fill_alpha: 255,
                stroke_alpha: 255,
                multiply: false,
            },
        }
    }

    fn dictionary(self) -> Dictionary {
        let mut dict = Dictionary::new();
        dict.set("Type", name("ExtGState"));
        dict.set("ca", Object::Real(self.fill_alpha as f32 / 255.0));
        dict.set("CA", Object::Real(self.stroke_alpha as f32 / 255.0));
        if self.multiply {
            dict.set("BM", name("Multiply"));
        }
        dict
    }
}

pub(super) fn name(text: &str) -> Object {
    Object::Name(text.as_bytes().to_vec())
}

fn rgb(color: PdfColor) -> Vec<Object> {
    vec![
        Object::Real(color.red() as f32 / 255.0),
        Object::Real(color.green() as f32 / 255.0),
        Object::Real(color.blue() as f32 / 255.0),
    ]
}

fn re_operands(rect: &PdfRect) -> Vec<Object> {
    vec![
        Object::Real(rect.left().value),
        Object::Real(rect.bottom().value),
        Object::Real(rect.right().value - rect.left().value),
        Object::Real(rect.top().value - rect.bottom().value),
    ]
}

fn clip_to(rect: &PdfRect) -> [Operation; 3] {
    [
        Operation::new("re", re_operands(rect)),
        Operation::new("W", vec![]),
        Operation::new("n", vec![]),
    ]
}

fn printed_name(prefix: &str, page: u32) -> Object {
    name(&format!("{prefix}{PRINTED_KEY}{page}"))
}

fn marks_stream(
    draws: &[PdfDraw],
    font: Option<&EmbeddedFont>,
    prefix: &str,
    states: &[GraphicsState],
    layered: bool,
) -> Result<Vec<u8>, CoreError> {
    let state_name = |draw: &PdfDraw| -> Result<Object, CoreError> {
        let wanted = GraphicsState::of(draw);
        let index = states
            .iter()
            .position(|s| *s == wanted)
            .ok_or_else(|| CoreError::Pdf("unregistered graphics state".to_owned()))?;
        Ok(name(&format!("{prefix}gs{index}")))
    };
    let mut ops = Vec::new();
    if layered {
        ops.push(Operation::new(
            "BDC",
            vec![name("OC"), name(&format!("{prefix}oc"))],
        ));
    }
    for draw in draws {
        ops.push(Operation::new("q", vec![]));
        ops.push(Operation::new("gs", vec![state_name(draw)?]));
        match draw {
            PdfDraw::Highlight { rect, fill } => {
                ops.push(Operation::new("rg", rgb(*fill)));
                ops.push(Operation::new("re", re_operands(rect)));
                ops.push(Operation::new("f", vec![]));
            }
            PdfDraw::Freeform {
                points,
                weight,
                nib,
                stroke,
            } => {
                ops.push(Operation::new("RG", rgb(*stroke)));
                ops.push(Operation::new("w", vec![Object::Real(*weight)]));
                let (cap, join) = match nib {
                    Nib::Round => (1_i64, 1_i64),
                    Nib::Square => (2_i64, 0_i64),
                };
                ops.push(Operation::new("J", vec![Object::Integer(cap)]));
                ops.push(Operation::new("j", vec![Object::Integer(join)]));
                for (index, (x, y)) in points.iter().enumerate() {
                    ops.push(Operation::new(
                        if index == 0 { "m" } else { "l" },
                        vec![Object::Real(*x), Object::Real(*y)],
                    ));
                }
                ops.push(Operation::new("S", vec![]));
            }
            PdfDraw::NoteCard { rect, fill, clip } => {
                ops.extend(clip_to(clip));
                ops.push(Operation::new("rg", rgb(*fill)));
                ops.push(Operation::new("RG", rgb(NOTE_BORDER)));
                ops.push(Operation::new("w", vec![Object::Real(HAIRLINE_PT)]));
                ops.push(Operation::new("re", re_operands(rect)));
                ops.push(Operation::new("B", vec![]));
            }
            PdfDraw::NoteText {
                x,
                baseline,
                text,
                size_pt,
                fill,
                clip,
            } => {
                let font = font.ok_or_else(|| CoreError::Pdf("unregistered font".to_owned()))?;
                ops.extend(clip_to(clip));
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new(
                    "Tf",
                    vec![
                        name(&format!("{prefix}{FONT_KEY}")),
                        Object::Real(*size_pt),
                    ],
                ));
                ops.push(Operation::new("rg", rgb(*fill)));
                ops.push(Operation::new(
                    "Td",
                    vec![Object::Real(*x), Object::Real(*baseline)],
                ));
                ops.push(Operation::new(
                    "Tj",
                    vec![Object::String(
                        font.codes_of(text)?,
                        StringFormat::Hexadecimal,
                    )],
                ));
                ops.push(Operation::new("ET", vec![]));
            }
            PdfDraw::PrintedNote { page, rect, clip } => {
                ops.extend(clip_to(clip));
                let [a, b, c, d] = [1.0, 0.0, 0.0, 1.0].map(Object::Real);
                let (x, y) = (rect.left().value, rect.top().value);
                ops.push(Operation::new(
                    "cm",
                    vec![a, b, c, d, Object::Real(x), Object::Real(y)],
                ));
                ops.push(Operation::new("Do", vec![printed_name(prefix, *page)]));
            }
        }
        ops.push(Operation::new("Q", vec![]));
    }
    if layered {
        ops.push(Operation::new("EMC", vec![]));
    }
    Content { operations: ops }.encode().map_err(lopdf_err)
}

fn deref<'a>(doc: &'a Document, object: &'a Object) -> Result<&'a Object, CoreError> {
    doc.dereference(object)
        .map(|(_, resolved)| resolved)
        .map_err(lopdf_err)
}

fn owned_sub_dict(doc: &Document, dict: &Dictionary, key: &[u8]) -> Dictionary {
    dict.get(key)
        .ok()
        .and_then(|v| deref(doc, v).ok())
        .and_then(|v| v.as_dict().ok())
        .cloned()
        .unwrap_or_else(Dictionary::new)
}

fn owned_sub_array(doc: &Document, dict: &Dictionary, key: &[u8]) -> Vec<Object> {
    dict.get(key)
        .ok()
        .and_then(|v| deref(doc, v).ok())
        .and_then(|v| v.as_array().ok())
        .cloned()
        .unwrap_or_default()
}

/// The page's resources, walking `/Parent` for an inherited dictionary.
pub(super) fn effective_resources(
    doc: &Document,
    page_id: ObjectId,
) -> Result<Dictionary, CoreError> {
    let mut id = page_id;
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).map_err(lopdf_err)?;
        if let Ok(value) = dict.get(b"Resources") {
            if let Ok(resolved) = deref(doc, value) {
                if let Ok(resources) = resolved.as_dict() {
                    return Ok(resources.clone());
                }
            }
        }
        match dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok()) {
            Some(parent) => id = parent,
            None => break,
        }
    }
    Ok(Dictionary::new())
}

fn free_prefix(
    properties: &Dictionary,
    fonts: &Dictionary,
    states: &Dictionary,
    state_count: usize,
    drawings: &Dictionary,
) -> Result<String, CoreError> {
    for attempt in 0..1000 {
        let prefix = if attempt == 0 {
            "HL".to_owned()
        } else {
            format!("HL{attempt}")
        };
        let taken = properties.has(format!("{prefix}oc").as_bytes())
            || fonts.has(format!("{prefix}{FONT_KEY}").as_bytes())
            || (0..state_count).any(|i| states.has(format!("{prefix}gs{i}").as_bytes()))
            || drawings
                .iter()
                .any(|(key, _)| key.starts_with(format!("{prefix}{PRINTED_KEY}").as_bytes()));
        if !taken {
            return Ok(prefix);
        }
    }
    Err(CoreError::Pdf(
        "could not find a free resource name prefix on this page".to_owned(),
    ))
}

pub(crate) fn write(
    source: &Path,
    destination: &Path,
    pages: &[PageDraw],
    font: &NoteFont,
    notes: Option<&[u8]>,
    layered: bool,
) -> Result<(), CoreError> {
    let bytes = std::fs::read(source).map_err(|e| crate::error::io_at(source, e))?;
    let previous = Document::load_mem(&bytes).map_err(lopdf_err)?;
    let previous_version = previous.version.clone();
    let page_ids = previous.get_pages();
    let catalog_id = previous
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(lopdf_err)?;
    let mut incremental = IncrementalDocument::create_from(bytes, previous);
    incremental.new_document.version = previous_version.clone();
    let ocg_id = layered.then(|| {
        let mut group = Dictionary::new();
        group.set("Type", name("OCG"));
        group.set("Name", Object::string_literal(LAYER_NAME));
        incremental.new_document.add_object(group)
    });
    let texts = pages.iter().flat_map(|page| &page.draws);
    let texts = texts.filter_map(|draw| match draw {
        PdfDraw::NoteText { text, .. } => Some(text.as_str()),
        _ => None,
    });
    let font = EmbeddedFont::add(&mut incremental.new_document, font, texts)?;
    let notes = match notes {
        Some(notes) => printed_notes(&mut incremental.new_document, notes, pages)?,
        None => HashMap::new(),
    };
    let mut states: Vec<(GraphicsState, ObjectId)> = Vec::new();
    for page in pages {
        for draw in &page.draws {
            let wanted = GraphicsState::of(draw);
            if !states.iter().any(|(s, _)| *s == wanted) {
                let id = incremental.new_document.add_object(wanted.dictionary());
                states.push((wanted, id));
            }
        }
    }
    for page in pages {
        let page_id = *page_ids.get(&(page.page_number as u32)).ok_or_else(|| {
            CoreError::Pdf(format!(
                "page {} is not in the document's page tree",
                page.page_number
            ))
        })?;
        write_page(
            &mut incremental,
            page,
            page_id,
            ocg_id,
            font.as_ref(),
            &notes,
            &states,
        )?;
    }
    if let Some(ocg_id) = ocg_id {
        write_catalog(&mut incremental, catalog_id, ocg_id, &previous_version)?;
    }
    let mut bytes = Vec::new();
    incremental
        .save_to(&mut bytes)
        .map_err(|e| crate::error::io_at(destination, e))?;
    // In place it would also change a PDF of the library that the destination is a second name of.
    crate::papers::fs::atomic_write(destination, &bytes)
}

/// The drawing of each printed note that is placed, by its page.
fn printed_notes(
    document: &mut Document,
    notes: &[u8],
    pages: &[PageDraw],
) -> Result<HashMap<u32, ObjectId>, CoreError> {
    let notes = Document::load_mem(notes).map_err(lopdf_err)?;
    let mut copier = Copier::new(&notes);
    let mut drawings = HashMap::new();
    for draw in pages.iter().flat_map(|page| &page.draws) {
        if let PdfDraw::PrintedNote { page, rect, .. } = draw {
            let (w, h) = (rect.width().value, rect.height().value);
            drawings.insert(*page, copier.form(document, *page, w, h)?);
        }
    }
    Ok(drawings)
}

fn write_page(
    incremental: &mut IncrementalDocument,
    page: &PageDraw,
    page_id: ObjectId,
    ocg_id: Option<ObjectId>,
    font: Option<&EmbeddedFont>,
    notes: &HashMap<u32, ObjectId>,
    states: &[(GraphicsState, ObjectId)],
) -> Result<(), CoreError> {
    let (page_dictionary, mut resources) = {
        let previous = incremental.get_prev_documents();
        (
            previous.get_dictionary(page_id).map_err(lopdf_err)?.clone(),
            effective_resources(previous, page_id)?,
        )
    };
    let (existing_properties, existing_fonts, existing_states, mut drawings) = {
        let previous = incremental.get_prev_documents();
        (
            owned_sub_dict(previous, &resources, b"Properties"),
            owned_sub_dict(previous, &resources, b"Font"),
            owned_sub_dict(previous, &resources, b"ExtGState"),
            owned_sub_dict(previous, &resources, b"XObject"),
        )
    };
    let mut page_states: Vec<GraphicsState> = Vec::new();
    for draw in &page.draws {
        let wanted = GraphicsState::of(draw);
        if !page_states.contains(&wanted) {
            page_states.push(wanted);
        }
    }
    let prefix = free_prefix(
        &existing_properties,
        &existing_fonts,
        &existing_states,
        page_states.len(),
        &drawings,
    )?;
    let content = marks_stream(&page.draws, font, &prefix, &page_states, ocg_id.is_some())?;
    if let Some(ocg_id) = ocg_id {
        let mut properties = existing_properties;
        properties.set(format!("{prefix}oc"), Object::Reference(ocg_id));
        resources.set("Properties", properties);
    }
    let mut extended_states = existing_states;
    for (index, state) in page_states.iter().enumerate() {
        let id = states
            .iter()
            .find(|(s, _)| s == state)
            .map(|(_, id)| *id)
            .ok_or_else(|| CoreError::Pdf("unregistered graphics state".to_owned()))?;
        extended_states.set(format!("{prefix}gs{index}"), Object::Reference(id));
    }
    resources.set("ExtGState", extended_states);
    if let Some(font) = font {
        if page
            .draws
            .iter()
            .any(|d| matches!(d, PdfDraw::NoteText { .. }))
        {
            let mut fonts = existing_fonts;
            fonts.set(format!("{prefix}{FONT_KEY}"), Object::Reference(font.id));
            resources.set("Font", fonts);
        }
    }
    let printed: Vec<(u32, ObjectId)> = page
        .draws
        .iter()
        .filter_map(|draw| match draw {
            PdfDraw::PrintedNote { page, .. } => Some((*page, *notes.get(page)?)),
            _ => None,
        })
        .collect();
    if !printed.is_empty() {
        for (page, id) in printed {
            drawings.set(
                format!("{prefix}{PRINTED_KEY}{page}"),
                Object::Reference(id),
            );
        }
        resources.set("XObject", drawings);
    }
    let mut contents = match page_dictionary.get(b"Contents") {
        Ok(Object::Array(items)) => items.clone(),
        Ok(Object::Reference(id)) => vec![Object::Reference(*id)],
        Ok(other) => {
            return Err(CoreError::Pdf(format!(
                "page {} has a /Contents that is neither a stream reference nor an array ({:?}); the export was refused",
                page.page_number,
                other.enum_variant()
            )))
        }
        Err(_) => Vec::new(),
    };
    let new_document = &mut incremental.new_document;
    let resources_id = new_document.add_object(resources);
    // Bracket the original content in q/Q so the appended marks start from the base state.
    let open_id = new_document.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let close_id = new_document.add_object(Stream::new(Dictionary::new(), b"\nQ\n".to_vec()));
    let marks_id = new_document.add_object(Stream::new(Dictionary::new(), content));
    contents.insert(0, Object::Reference(open_id));
    contents.push(Object::Reference(close_id));
    contents.push(Object::Reference(marks_id));
    incremental
        .opt_clone_object_to_new_document(page_id)
        .map_err(lopdf_err)?;
    let page_dictionary = incremental
        .new_document
        .get_object_mut(page_id)
        .and_then(Object::as_dict_mut)
        .map_err(lopdf_err)?;
    page_dictionary.set("Contents", Object::Array(contents));
    page_dictionary.set("Resources", Object::Reference(resources_id));
    Ok(())
}

fn write_catalog(
    incremental: &mut IncrementalDocument,
    catalog_id: ObjectId,
    ocg_id: ObjectId,
    previous_version: &str,
) -> Result<(), CoreError> {
    let (mut optional_content, mut configuration, mut groups, mut order) = {
        let previous = incremental.get_prev_documents();
        let catalog = previous.get_dictionary(catalog_id).map_err(lopdf_err)?;
        let optional_content = owned_sub_dict(previous, catalog, b"OCProperties");
        let configuration = owned_sub_dict(previous, &optional_content, b"D");
        let groups = owned_sub_array(previous, &optional_content, b"OCGs");
        let order = owned_sub_array(previous, &configuration, b"Order");
        (optional_content, configuration, groups, order)
    };
    groups.push(Object::Reference(ocg_id));
    order.push(Object::Reference(ocg_id));
    if !configuration.has(b"Name") {
        configuration.set("Name", Object::string_literal(CONFIG_NAME));
    }
    configuration.set("Order", Object::Array(order));
    optional_content.set("OCGs", Object::Array(groups));
    optional_content.set("D", Object::Dictionary(configuration));
    let raise_version = previous_version
        .parse::<f32>()
        .map(|v| v < OC_VERSION)
        .unwrap_or(true);
    incremental
        .opt_clone_object_to_new_document(catalog_id)
        .map_err(lopdf_err)?;
    let catalog = incremental
        .new_document
        .get_object_mut(catalog_id)
        .and_then(Object::as_dict_mut)
        .map_err(lopdf_err)?;
    catalog.set("OCProperties", Object::Dictionary(optional_content));
    if raise_version {
        catalog.set("Version", name("1.5"));
    }
    Ok(())
}
