//! The fonts note text can be exported in: one that comes with the app and those installed on
//! this computer.

use crate::error::CoreError;
use fontdb::Database;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use ttf_parser::{name_id, Face, Language};

const NOTO_SANS_KR: &[u8] = include_bytes!("../../assets/fonts/NotoSansKR-Regular.ttf");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledFont {
    /// The PostScript name, which differs between the faces of a family.
    pub id: String,
    pub name: String,
}

pub(crate) struct NoteFont {
    pub(crate) name: String,
    pub(crate) program: Cow<'static, [u8]>,
    pub(crate) size_pt: f32,
}

impl NoteFont {
    pub(crate) fn face(&self) -> Result<Face<'_>, CoreError> {
        Face::parse(&self.program, 0)
            .map_err(|e| CoreError::Pdf(format!("the font {} could not be read: {e}", self.name)))
    }
}

fn system_fonts() -> Database {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    fonts
}

/// The full name of a font whose file a PDF can embed as it is: one face with TrueType outlines,
/// neither a collection nor a font with CFF outlines or bitmaps.
fn embeddable_name(program: &[u8]) -> Option<String> {
    if ttf_parser::fonts_in_collection(program).is_some() {
        return None;
    }
    let face = Face::parse(program, 0).ok()?;
    face.tables().glyf?;
    let mut names: Vec<_> = face
        .names()
        .into_iter()
        .filter(|name| name.name_id == name_id::FULL_NAME && name.is_unicode())
        .collect();
    names.sort_by_key(|name| name.language() != Language::English_UnitedStates);
    names.first()?.to_string()
}

pub(crate) fn installed() -> Vec<InstalledFont> {
    let fonts = system_fonts();
    let mut found: Vec<InstalledFont> = fonts
        .faces()
        .filter(|face| !face.post_script_name.is_empty())
        .filter_map(|face| {
            let name = fonts.with_face_data(face.id, |program, _| embeddable_name(program));
            Some(InstalledFont {
                id: face.post_script_name.clone(),
                name: name??,
            })
        })
        .collect();
    found.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    found.dedup_by(|a, b| a.id == b.id);
    found
}

/// The installed font with an id, or the app's own when there is no id or no such font.
pub(crate) fn note_font(id: Option<&str>, size_pt: f32) -> NoteFont {
    let chosen = id.and_then(|id| {
        let fonts = system_fonts();
        let mut faces = fonts.faces().filter(|face| face.post_script_name == id);
        faces.find_map(|face| {
            fonts.with_face_data(face.id, |program, _| {
                Some(NoteFont {
                    name: embeddable_name(program)?,
                    program: Cow::Owned(program.to_vec()),
                    size_pt,
                })
            })?
        })
    });
    chosen.unwrap_or(NoteFont {
        name: "Noto Sans KR".to_owned(),
        program: Cow::Borrowed(NOTO_SANS_KR),
        size_pt,
    })
}
