//! Pages of one PDF as drawings that a page of another can place.

use super::writer::{effective_resources, lopdf_err, name};
use crate::error::CoreError;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, HashMap};

/// Copies pages of `from` into `to`, with what they are drawn with. What several pages share is
/// copied once.
pub(super) struct Copier<'a> {
    from: &'a Document,
    pages: BTreeMap<u32, ObjectId>,
    copied: HashMap<ObjectId, ObjectId>,
}

impl<'a> Copier<'a> {
    pub(super) fn new(from: &'a Document) -> Copier<'a> {
        Copier {
            from,
            pages: from.get_pages(),
            copied: HashMap::new(),
        }
    }

    /// The top left `w` x `h` points of a page as a form whose origin is the top left corner.
    pub(super) fn form(
        &mut self,
        to: &mut Document,
        page: u32,
        w: f32,
        h: f32,
    ) -> Result<ObjectId, CoreError> {
        let id = *self
            .pages
            .get(&page)
            .ok_or_else(|| CoreError::Pdf(format!("the notes were printed without page {page}")))?;
        let dictionary = self.from.get_dictionary(id).map_err(lopdf_err)?;
        let (left, top) = self.top_left(id)?;
        let resources = effective_resources(self.from, id)?;
        let mut form = Dictionary::new();
        form.set("Type", name("XObject"));
        form.set("Subtype", name("Form"));
        let real = |values: [f32; 4]| Object::Array(values.map(Object::Real).to_vec());
        form.set("BBox", real([left, top - h, left + w, top]));
        let [a, b, c, d] = [1.0, 0.0, 0.0, 1.0].map(Object::Real);
        let matrix = vec![a, b, c, d, Object::Real(-left), Object::Real(-top)];
        form.set("Matrix", Object::Array(matrix));
        form.set("Resources", self.copy(to, &Object::Dictionary(resources))?);
        // Says how what is see-through on the page is mixed.
        if let Ok(group) = dictionary.get(b"Group") {
            form.set("Group", self.copy(to, group)?);
        }
        let mut stream = Stream::new(form, self.from.get_page_content(id));
        stream.compress().map_err(lopdf_err)?;
        Ok(to.add_object(stream))
    }

    fn top_left(&self, mut id: ObjectId) -> Result<(f32, f32), CoreError> {
        loop {
            let dictionary = self.from.get_dictionary(id).map_err(lopdf_err)?;
            if let Ok(media) = dictionary.get(b"MediaBox") {
                let (_, media) = self.from.dereference(media).map_err(lopdf_err)?;
                let sides = media.as_array().map_err(lopdf_err)?;
                let side = |at: usize| match sides.get(at) {
                    Some(side) => side.as_float().map_err(lopdf_err),
                    None => Err(CoreError::Pdf("a printed page has no size".to_owned())),
                };
                return Ok((side(0)?.min(side(2)?), side(1)?.max(side(3)?)));
            }
            id = dictionary
                .get(b"Parent")
                .and_then(Object::as_reference)
                .map_err(lopdf_err)?;
        }
    }

    fn copy(&mut self, to: &mut Document, object: &Object) -> Result<Object, CoreError> {
        Ok(match object {
            Object::Reference(id) => {
                if let Some(copy) = self.copied.get(id) {
                    return Ok(Object::Reference(*copy));
                }
                let copy = to.new_object_id();
                // Before what it refers to, which can refer back to it.
                self.copied.insert(*id, copy);
                let original = self.from.get_object(*id).map_err(lopdf_err)?;
                let object = self.copy(to, original)?;
                to.objects.insert(copy, object);
                Object::Reference(copy)
            }
            Object::Array(items) => Object::Array(
                items
                    .iter()
                    .map(|item| self.copy(to, item))
                    .collect::<Result<_, _>>()?,
            ),
            Object::Dictionary(entries) => Object::Dictionary(self.copy_entries(to, entries)?),
            Object::Stream(stream) => {
                let mut copy = stream.clone();
                copy.dict = self.copy_entries(to, &stream.dict)?;
                Object::Stream(copy)
            }
            other => other.clone(),
        })
    }

    fn copy_entries(
        &mut self,
        to: &mut Document,
        entries: &Dictionary,
    ) -> Result<Dictionary, CoreError> {
        let mut copy = Dictionary::new();
        for (key, value) in entries {
            copy.set(key.clone(), self.copy(to, value)?);
        }
        Ok(copy)
    }
}
