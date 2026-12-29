//! The note font in an exported PDF, with only the glyphs that the notes use.

use super::font::NoteFont;
use super::writer::{lopdf_err, name};
use crate::error::CoreError;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt::Write;
use subsetter::GlyphRemapper;
use ttf_parser::{name_id, Face, GlyphId};

/// The flag of a font that is not limited to the standard Latin letters.
const SYMBOLIC: i64 = 4;
/// The most entries a block of a character map may have.
const MAP_BLOCK: usize = 100;

pub(super) struct EmbeddedFont {
    pub(super) id: ObjectId,
    /// In order; the code of each is its position, from 1. A code stands for a character and not
    /// for a glyph, as characters that share a glyph would be copied as one of them.
    chars: Vec<char>,
}

impl EmbeddedFont {
    /// Adds what draws `texts` to a document. None when there is no text.
    pub(super) fn add<'a>(
        document: &mut Document,
        font: &NoteFont,
        texts: impl Iterator<Item = &'a str>,
    ) -> Result<Option<EmbeddedFont>, CoreError> {
        let chars: BTreeSet<char> = texts.flat_map(str::chars).collect();
        if chars.is_empty() {
            return Ok(None);
        }
        let chars: Vec<char> = chars.into_iter().collect();
        let face = font.face()?;
        let glyphs = chars
            .iter()
            .map(|ch| glyph_of(&face, *ch))
            .collect::<Result<Vec<_>, _>>()?;
        let mut kept = GlyphRemapper::new();
        let glyph_of_code: Vec<u8> = std::iter::once(0)
            .chain(glyphs.iter().map(|glyph| kept.remap(glyph.0)))
            .flat_map(u16::to_be_bytes)
            .collect();
        let program = subsetter::subset(&font.program, 0, &kept).map_err(|e| {
            CoreError::Pdf(format!("the font {} could not be reduced: {e}", font.name))
        })?;

        let base_font = name(&format!(
            "{}+{}",
            tag(&program),
            post_script_name(&face, font)
        ));
        let widths = glyphs.iter().map(|glyph| {
            let advance = face.glyph_hor_advance(*glyph).unwrap_or(0);
            per_mille(&face, advance.into())
        });
        let widths = vec![Object::Integer(1), Object::Array(widths.collect())];

        let mut system = Dictionary::new();
        system.set("Registry", Object::string_literal("Adobe"));
        system.set("Ordering", Object::string_literal("Identity"));
        system.set("Supplement", Object::Integer(0));
        let descriptor = descriptor(document, &face, base_font.clone(), program)?;
        let glyph_of_code = add_stream(document, Dictionary::new(), glyph_of_code)?;
        let mut descendant = Dictionary::new();
        descendant.set("Type", name("Font"));
        descendant.set("Subtype", name("CIDFontType2"));
        descendant.set("BaseFont", base_font.clone());
        descendant.set("CIDSystemInfo", system);
        descendant.set("FontDescriptor", Object::Reference(descriptor));
        descendant.set("W", Object::Array(widths));
        descendant.set("CIDToGIDMap", Object::Reference(glyph_of_code));
        let descendant = document.add_object(descendant);

        let to_unicode = add_stream(document, Dictionary::new(), unicode_map(&chars))?;
        let mut root = Dictionary::new();
        root.set("Type", name("Font"));
        root.set("Subtype", name("Type0"));
        root.set("BaseFont", base_font);
        root.set("Encoding", name("Identity-H"));
        root.set("DescendantFonts", vec![Object::Reference(descendant)]);
        root.set("ToUnicode", Object::Reference(to_unicode));
        Ok(Some(EmbeddedFont {
            id: document.add_object(root),
            chars,
        }))
    }

    pub(super) fn codes_of(&self, text: &str) -> Result<Vec<u8>, CoreError> {
        let mut codes = Vec::with_capacity(text.len() * 2);
        for ch in text.chars() {
            let at = self.chars.binary_search(&ch).map_err(|_| missing(ch))?;
            codes.extend_from_slice(&(at as u16 + 1).to_be_bytes());
        }
        Ok(codes)
    }
}

fn missing(ch: char) -> CoreError {
    CoreError::Pdf(format!(
        "note text contains U+{:04X}, which the note font does not have",
        ch as u32
    ))
}

fn glyph_of(face: &Face<'_>, ch: char) -> Result<GlyphId, CoreError> {
    face.glyph_index(ch).ok_or_else(|| missing(ch))
}

/// A measure of the font in thousandths of its size, as a PDF has them.
fn per_mille(face: &Face<'_>, units: f32) -> Object {
    Object::Real(units * 1000.0 / f32::from(face.units_per_em()))
}

fn post_script_name(face: &Face<'_>, font: &NoteFont) -> String {
    let names = face.names().into_iter();
    let mut names = names.filter(|name| name.name_id == name_id::POST_SCRIPT_NAME);
    names
        .find_map(|name| name.to_string())
        .unwrap_or_else(|| font.name.replace(' ', ""))
}

/// Six capitals that tell parts of the same font in one file apart.
fn tag(program: &[u8]) -> String {
    let digest = Sha256::digest(program);
    let letters = digest.iter().take(6);
    letters.map(|byte| char::from(b'A' + byte % 26)).collect()
}

fn add_stream(
    document: &mut Document,
    dictionary: Dictionary,
    content: Vec<u8>,
) -> Result<ObjectId, CoreError> {
    let mut stream = Stream::new(dictionary, content);
    stream.compress().map_err(lopdf_err)?;
    Ok(document.add_object(stream))
}

fn descriptor(
    document: &mut Document,
    face: &Face<'_>,
    base_font: Object,
    program: Vec<u8>,
) -> Result<ObjectId, CoreError> {
    let mut length = Dictionary::new();
    length.set("Length1", Object::Integer(program.len() as i64));
    let program = add_stream(document, length, program)?;
    let bounds = face.global_bounding_box();
    let bounds = [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max];
    let bounds = bounds.map(|side| per_mille(face, side.into()));
    let capital = face.capital_height().unwrap_or(face.ascender());
    let mut descriptor = Dictionary::new();
    descriptor.set("Type", name("FontDescriptor"));
    descriptor.set("FontName", base_font);
    descriptor.set("Flags", Object::Integer(SYMBOLIC));
    descriptor.set("FontBBox", bounds.to_vec());
    descriptor.set("ItalicAngle", Object::Real(face.italic_angle()));
    descriptor.set("Ascent", per_mille(face, face.ascender().into()));
    descriptor.set("Descent", per_mille(face, face.descender().into()));
    descriptor.set("CapHeight", per_mille(face, capital.into()));
    // Required, and 0 says that it is not known: a TrueType font does not tell it.
    descriptor.set("StemV", Object::Integer(0));
    descriptor.set("FontFile2", Object::Reference(program));
    Ok(document.add_object(descriptor))
}

/// The character map that tells which text the codes stand for.
fn unicode_map(chars: &[char]) -> Vec<u8> {
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<String> = (1..)
        .zip(chars)
        .map(|(code, ch): (u16, _)| {
            let mut entry = format!("<{code:04X}> <");
            for unit in ch.encode_utf16(&mut [0; 2]) {
                let _ = write!(entry, "{unit:04X}");
            }
            entry + ">\n"
        })
        .collect();
    for block in entries.chunks(MAP_BLOCK) {
        let _ = write!(
            map,
            "{} beginbfchar\n{}endbfchar\n",
            block.len(),
            block.concat()
        );
    }
    map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    map.into_bytes()
}
