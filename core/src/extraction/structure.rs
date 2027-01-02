//! What a PDF stores about itself: citation links, named places, bookmarks, figures and its
//! own identifiers.

use super::figures::{self, Figure};
use super::{DocumentLink, LinkKind, LinkTarget};
use crate::error::CoreError;
use crate::geometry::{Bounds, Frame};
use crate::identifiers;
use lopdf::{decode_text_string, Dictionary, Document, LoadOptions, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// Whether a place is an entry of the bibliography, which hyperref names `cite.<key>`.
pub(crate) fn is_citation(name: &[u8]) -> bool {
    name.starts_with(b"cite.") || entry_number(name).is_some()
}

/// Which entry of the bibliography a place is, by the names that the typesetting of the publishers
/// gives.
pub(crate) fn entry_number(name: &[u8]) -> Option<usize> {
    let name = std::str::from_utf8(name).ok()?;
    // InDesign puts the file before the name and an id after it.
    let (is_from_indesign, name) = match name.split_once(".indd:") {
        Some((_, name)) => (true, name.split([':', '-']).next().unwrap_or(name)),
        None => (false, name),
    };
    let kind = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[kind.len()..];
    let number = digits.parse().ok()?;
    match kind {
        // Springer and eLife.
        "CR" | "R" if is_from_indesign => Some(number),
        // Nature, ACS, IEEE, Elsevier and Oxford.
        "bm_CR" | "mk:ref" | "F.citation." | "bib" | "lb" | "ref" => Some(number),
        // Elsevier counts these in fives, as `b0005`.
        "b" => (digits.len() == 4 && number % 5 == 0).then_some(number / 5),
        // PLOS, where the same with an `L` is the way back into the text.
        _ if kind.starts_with('R') && kind.ends_with(".ref") => Some(number),
        // Oxford, where the same with a `b` is the way back.
        _ if kind.starts_with('l') && kind.ends_with("-B") => Some(number),
        // Wiley.
        _ => kind.ends_with("-bib-").then_some(number),
    }
}

/// A name that is set in UTF-16, as Nature does, in the bytes that it has elsewhere.
fn decoded(name: &[u8]) -> Vec<u8> {
    let Some(units) = name.strip_prefix(&[0xFE, 0xFF]) else {
        return name.to_vec();
    };
    let units = units.chunks_exact(2);
    let units: Vec<u16> = units.map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units).into_bytes()
}

/// Some publishers name an entry twice, `cite.<name>` as hyperref does and `<name>`.
fn hyperref_twin(name: &[u8]) -> Vec<u8> {
    [b"cite.", name].concat()
}

/// hyperref names the place of what LaTeX numbers `<counter>.<number>`.
fn link_kind(name: &[u8]) -> Option<LinkKind> {
    let dot = name.iter().position(|c| *c == b'.')?;
    match &name[..dot] {
        b"figure" | b"subfigure" => Some(LinkKind::Figure),
        b"table" => Some(LinkKind::Table),
        b"equation" => Some(LinkKind::Equation),
        // The second is the counter of the package algorithm2e.
        b"algorithm" | b"algocf" => Some(LinkKind::Algorithm),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub page: i32,
    /// Absent when the document stores only a height, as the ICML style does.
    pub x: Option<f64>,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CitationLink {
    pub target: Vec<u8>,
    pub page: i32,
    pub bounds: Bounds,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlaceLink {
    pub page: i32,
    pub bounds: Bounds,
    pub place: Place,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WebLink {
    pub page: i32,
    pub bounds: Bounds,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Bookmark {
    pub title: String,
    pub level: i32,
    pub place: Place,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredIds {
    pub arxiv_id: Option<String>,
    pub doi: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Structure {
    /// Links to bibliography entries, in the order the document stores them.
    pub citations: Vec<CitationLink>,
    /// Links to other places than those with a name that tells what is there.
    pub place_links: Vec<PlaceLink>,
    pub web_links: Vec<WebLink>,
    /// In the order the document stores them.
    pub links: Vec<DocumentLink>,
    pub places: BTreeMap<Vec<u8>, Place>,
    pub bookmarks: Vec<Bookmark>,
    pub figures: Vec<Figure>,
}

pub(super) struct Reader<'d> {
    pub(super) doc: &'d Document,
    pub(super) pages: Vec<ObjectId>,
    pub(super) frames: Vec<Frame>,
    number_of: HashMap<ObjectId, i32>,
}

pub(super) const MAX_TREE_DEPTH: u8 = 32;

impl<'d> Reader<'d> {
    fn new(doc: &'d Document) -> Reader<'d> {
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        let number_of = pages
            .iter()
            .enumerate()
            .map(|(i, id)| (*id, i as i32 + 1))
            .collect();
        let mut reader = Reader {
            doc,
            pages,
            frames: Vec::new(),
            number_of,
        };
        reader.frames = reader.pages.iter().map(|id| reader.frame(*id)).collect();
        reader
    }

    pub(super) fn resolve(&self, object: &'d Object) -> Option<&'d Object> {
        self.doc.dereference(object).ok().map(|(_, value)| value)
    }

    pub(super) fn get(&self, dict: &'d Dictionary, key: &[u8]) -> Option<&'d Object> {
        dict.get(key).ok().and_then(|value| self.resolve(value))
    }

    pub(super) fn dict(&self, dict: &'d Dictionary, key: &[u8]) -> Option<&'d Dictionary> {
        self.get(dict, key)?.as_dict().ok()
    }

    pub(super) fn numbers(&self, object: &'d Object) -> Option<Vec<f64>> {
        object
            .as_array()
            .ok()?
            .iter()
            .map(|o| self.resolve(o)?.as_float().ok().map(f64::from))
            .collect()
    }

    pub(super) fn inherited(&self, page: ObjectId, key: &[u8]) -> Option<&'d Object> {
        let mut id = page;
        for _ in 0..MAX_TREE_DEPTH {
            let dict = self.doc.get_dictionary(id).ok()?;
            if let Some(value) = self.get(dict, key) {
                return Some(value);
            }
            id = dict.get(b"Parent").ok()?.as_reference().ok()?;
        }
        None
    }

    fn frame(&self, page: ObjectId) -> Frame {
        let rect = |key: &[u8]| {
            self.inherited(page, key)
                .and_then(|o| self.numbers(o))
                .filter(|n| n.len() == 4)
                .map(|n| {
                    [
                        n[0].min(n[2]),
                        n[1].min(n[3]),
                        n[0].max(n[2]),
                        n[1].max(n[3]),
                    ]
                })
        };
        let media = rect(b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
        // The visible page is the crop box cut to the media box, which is what PDFium renders.
        let visible = rect(b"CropBox").map_or(media, |crop| {
            [
                crop[0].max(media[0]),
                crop[1].max(media[1]),
                crop[2].min(media[2]),
                crop[3].min(media[3]),
            ]
        });
        Frame {
            left: visible[0],
            bottom: visible[1],
            right: visible[2],
            top: visible[3],
            rotation: self
                .inherited(page, b"Rotate")
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0)
                .rem_euclid(360),
        }
    }

    /// An explicit destination: `[page /XYZ left top zoom]` and its relatives.
    fn explicit_place(&self, destination: &'d Object) -> Option<Place> {
        let destination = self.resolve(destination)?;
        if let Ok(dict) = destination.as_dict() {
            return self.explicit_place(dict.get(b"D").ok()?);
        }
        let items = destination.as_array().ok()?;
        let page = match items.first()? {
            Object::Reference(id) => *self.number_of.get(id)?,
            Object::Integer(index) => i32::try_from(*index).ok()? + 1,
            _ => return None,
        };
        let frame = self.frames.get(usize::try_from(page - 1).ok()?)?;
        let number = |i: usize| {
            items
                .get(i)
                .and_then(|o| self.resolve(o))
                .and_then(|o| o.as_float().ok())
                .map(f64::from)
        };
        let kind = items.get(1).and_then(|o| o.as_name().ok()).unwrap_or(b"");
        let (x, y) = match kind {
            b"XYZ" => (number(2), number(3)),
            b"FitH" | b"FitBH" => (None, number(2)),
            b"FitR" => (number(2), number(5)),
            _ => (None, None),
        };
        let point = frame.point(x.unwrap_or(frame.left), y.unwrap_or(frame.top));
        Some(Place {
            page,
            // Nothing is printed at the very edge of a page, so a place there names no column.
            x: x.and(Some(point.x)).filter(|x| *x > 0.0),
            y: point.y,
        })
    }

    fn collect_names(&self, node: &'d Dictionary, depth: u8, out: &mut BTreeMap<Vec<u8>, Place>) {
        if depth >= MAX_TREE_DEPTH {
            return;
        }
        if let Some(names) = self.get(node, b"Names").and_then(|o| o.as_array().ok()) {
            for pair in names.chunks_exact(2) {
                if let (Some(Object::String(name, _)), Some(place)) =
                    (self.resolve(&pair[0]), self.explicit_place(&pair[1]))
                {
                    out.insert(decoded(name), place);
                }
            }
        }
        if let Some(kids) = self.get(node, b"Kids").and_then(|o| o.as_array().ok()) {
            for kid in kids {
                if let Some(kid) = self.resolve(kid).and_then(|o| o.as_dict().ok()) {
                    self.collect_names(kid, depth + 1, out);
                }
            }
        }
    }

    fn places(&self) -> BTreeMap<Vec<u8>, Place> {
        let mut out = BTreeMap::new();
        let Ok(catalog) = self.doc.catalog() else {
            return out;
        };
        if let Some(dests) = self.dict(catalog, b"Dests") {
            for (name, destination) in dests.iter() {
                if let Some(place) = self.explicit_place(destination) {
                    out.insert(name.clone(), place);
                }
            }
        }
        if let Some(tree) = self
            .dict(catalog, b"Names")
            .and_then(|names| self.dict(names, b"Dests"))
        {
            self.collect_names(tree, 0, &mut out);
        }
        let twins: Vec<Vec<u8>> = out
            .keys()
            .filter(|name| out.contains_key(&hyperref_twin(name)))
            .cloned()
            .collect();
        for name in twins {
            out.remove(&name);
        }
        out
    }

    /// A link or a bookmark carries its target as `/Dest` or as the `/D` of a go-to action.
    fn target(&self, owner: &'d Dictionary) -> Option<&'d Object> {
        if let Some(destination) = self.get(owner, b"Dest") {
            return Some(destination);
        }
        let action = self.dict(owner, b"A")?;
        (self.get(action, b"S")?.as_name().ok()? == b"GoTo")
            .then(|| self.get(action, b"D"))
            .flatten()
    }

    fn place_of(&self, target: &'d Object, places: &BTreeMap<Vec<u8>, Place>) -> Option<Place> {
        match target {
            Object::String(name, _) | Object::Name(name) => places.get(&decoded(name)).copied(),
            other => self.explicit_place(other),
        }
    }

    fn read_links(&self, out: &mut Structure) {
        for (index, page) in self.pages.iter().enumerate() {
            let number = index as i32 + 1;
            let frame = self.frames[index];
            let Some(annotations) = self
                .doc
                .get_dictionary(*page)
                .ok()
                .and_then(|dict| self.get(dict, b"Annots"))
                .and_then(|o| o.as_array().ok())
            else {
                continue;
            };
            for annotation in annotations {
                let Some(link) = self.resolve(annotation).and_then(|o| o.as_dict().ok()) else {
                    continue;
                };
                if self.get(link, b"Subtype").and_then(|o| o.as_name().ok()) != Some(b"Link") {
                    continue;
                }
                let Some(rect) = self
                    .get(link, b"Rect")
                    .and_then(|o| self.numbers(o))
                    .filter(|n| n.len() == 4)
                else {
                    continue;
                };
                let bounds = frame.bounds([rect[0], rect[1], rect[2], rect[3]]);
                let target = self.target(link);
                let name = match target {
                    Some(Object::String(name, _) | Object::Name(name)) => {
                        let name = decoded(name);
                        let twin = hyperref_twin(&name);
                        Some(match out.places.contains_key(&twin) {
                            true => twin,
                            false => name,
                        })
                    }
                    _ => None,
                };
                let place = match &name {
                    Some(name) => out.places.get(name).copied(),
                    None => target.and_then(|target| self.explicit_place(target)),
                };
                if let Some(name) = name.as_ref().filter(|name| is_citation(name)) {
                    out.citations.push(CitationLink {
                        target: name.clone(),
                        page: number,
                        bounds,
                    });
                } else if let Some(place) = place {
                    match name.as_deref().and_then(link_kind) {
                        Some(kind) => out.links.push(DocumentLink {
                            kind,
                            page: number,
                            bounds,
                            printed: String::new(),
                            target: LinkTarget {
                                page: place.page,
                                y: place.y,
                            },
                        }),
                        None => out.place_links.push(PlaceLink {
                            page: number,
                            bounds,
                            place,
                        }),
                    }
                } else if let Some(Object::String(uri, _)) = self
                    .dict(link, b"A")
                    .and_then(|action| self.get(action, b"URI"))
                {
                    out.web_links.push(WebLink {
                        page: number,
                        bounds,
                        uri: String::from_utf8_lossy(uri).into_owned(),
                    });
                }
            }
        }
    }

    fn walk_bookmarks(
        &self,
        first: ObjectId,
        level: i32,
        seen: &mut HashSet<ObjectId>,
        places: &BTreeMap<Vec<u8>, Place>,
        out: &mut Vec<Bookmark>,
    ) {
        let mut next = Some(first);
        while let Some(id) = next {
            // A damaged file can link its bookmarks in a circle.
            if !seen.insert(id) {
                return;
            }
            let Ok(item) = self.doc.get_dictionary(id) else {
                return;
            };
            let title = self
                .get(item, b"Title")
                .and_then(|o| decode_text_string(o).ok())
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty());
            let place = self.target(item).and_then(|t| self.place_of(t, places));
            if let (Some(title), Some(place)) = (title, place) {
                out.push(Bookmark {
                    title,
                    level,
                    place,
                });
            }
            if let Some(child) = item.get(b"First").ok().and_then(|o| o.as_reference().ok()) {
                self.walk_bookmarks(child, level + 1, seen, places, out);
            }
            next = item.get(b"Next").ok().and_then(|o| o.as_reference().ok());
        }
    }

    fn bookmarks(&self, places: &BTreeMap<Vec<u8>, Place>) -> Vec<Bookmark> {
        let mut out = Vec::new();
        if let Some(first) = self
            .doc
            .catalog()
            .ok()
            .and_then(|catalog| self.dict(catalog, b"Outlines"))
            .and_then(|outlines| outlines.get(b"First").ok())
            .and_then(|o| o.as_reference().ok())
        {
            self.walk_bookmarks(first, 0, &mut HashSet::new(), places, &mut out);
        }
        out
    }

    fn ids(&self) -> StoredIds {
        let mut ids = StoredIds::default();
        let Some(info) = self
            .doc
            .trailer
            .get(b"Info")
            .ok()
            .and_then(|o| self.resolve(o))
            .and_then(|o| o.as_dict().ok())
        else {
            return ids;
        };
        for (key, value) in info.iter() {
            let Some(text) = self.resolve(value).and_then(|o| decode_text_string(o).ok()) else {
                continue;
            };
            if key.eq_ignore_ascii_case(b"arXivID") {
                ids.arxiv_id = identifiers::arxiv_id_from(&text);
            } else if key.eq_ignore_ascii_case(b"DOI") {
                ids.doi = identifiers::doi_from(&text);
            }
        }
        ids
    }
}

/// Takes the pixels out of an image, which are most of many files and are not looked at.
fn without_pixels(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    let Ok(stream) = object.as_stream_mut() else {
        return Some((id, object.clone()));
    };
    let subtype = stream.dict.get(b"Subtype").and_then(Object::as_name);
    if subtype.is_ok_and(|name| name == b"Image") {
        // Not empty, as `lopdf` reads the content of an empty stream again.
        stream.content = vec![0];
    }
    // `lopdf` keeps what the reference points to; it takes the returned object only for those
    // inside of an object stream, and a stream cannot be one.
    Some((id, Object::Null))
}

fn load(path: &Path) -> Result<Document, CoreError> {
    let options = LoadOptions::with_filter(without_pixels);
    Document::load_with_options(path, options)
        .map_err(|e| CoreError::Pdf(format!("{}: {e}", path.display())))
}

pub(crate) fn read(path: &Path) -> Result<Structure, CoreError> {
    let doc = load(path)?;
    let reader = Reader::new(&doc);
    let places = reader.places();
    let mut out = Structure {
        bookmarks: reader.bookmarks(&places),
        figures: figures::read(&reader),
        places,
        ..Structure::default()
    };
    reader.read_links(&mut out);
    Ok(out)
}

/// Only the bookmarks, which takes a small part of the time of [`read`].
pub(crate) fn read_bookmarks(path: &Path) -> Result<Vec<Bookmark>, CoreError> {
    let doc = load(path)?;
    let reader = Reader::new(&doc);
    Ok(reader.bookmarks(&reader.places()))
}

/// Only the identifiers a PDF carries about itself.
pub(crate) fn read_ids(path: &Path) -> Result<StoredIds, CoreError> {
    let doc = load(path)?;
    Ok(Reader::new(&doc).ids())
}
