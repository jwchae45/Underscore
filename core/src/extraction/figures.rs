//! Where a page's figures are, read from its drawing instructions.

use super::structure::{Reader, MAX_TREE_DEPTH};
use crate::geometry::Bounds;
use lopdf::content::Content;
use lopdf::{Dictionary, Object, Stream};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::ScopedJoinHandle;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub page: i32,
    pub bounds: Bounds,
}

/// `x' = a x + c y + e`, `y' = b x + d y + f`: PDF's matrix convention.
#[derive(Debug, Clone, Copy)]
struct Matrix([f64; 6]);

impl Matrix {
    const IDENTITY: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn from(numbers: &[f64]) -> Option<Matrix> {
        numbers.try_into().ok().map(Matrix)
    }

    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    /// `self` first, then `outer`.
    fn then(&self, outer: &Matrix) -> Matrix {
        let [a, b, c, d, e, f] = self.0;
        let (e, f) = outer.apply(e, f);
        let [oa, ob, oc, od, _, _] = outer.0;
        Matrix([
            a * oa + b * oc,
            a * ob + b * od,
            c * oa + d * oc,
            c * ob + d * od,
            e,
            f,
        ])
    }

    fn rect(&self, [x0, y0, x1, y1]: [f64; 4]) -> Rect {
        [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
            .into_iter()
            .fold(Rect::EMPTY, |rect, (x, y)| rect.with(self.apply(x, y)))
    }
}

/// A box in the page's user space.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

/// Producers round coordinates, so a box this close to an edge reaches it.
const EDGE_SLACK_PT: f64 = 1.0;

impl Rect {
    const EMPTY: Rect = Rect {
        left: f64::INFINITY,
        bottom: f64::INFINITY,
        right: f64::NEG_INFINITY,
        top: f64::NEG_INFINITY,
    };

    fn is_empty(&self) -> bool {
        self.right <= self.left || self.top <= self.bottom
    }

    fn with(self, (x, y): (f64, f64)) -> Rect {
        Rect {
            left: self.left.min(x),
            bottom: self.bottom.min(y),
            right: self.right.max(x),
            top: self.top.max(y),
        }
    }

    fn cut(self, by: Rect) -> Rect {
        Rect {
            left: self.left.max(by.left),
            bottom: self.bottom.max(by.bottom),
            right: self.right.min(by.right),
            top: self.top.min(by.top),
        }
    }

    fn is_as_wide_as(&self, page: Rect) -> bool {
        self.left <= page.left + EDGE_SLACK_PT && self.right >= page.right - EDGE_SLACK_PT
    }

    fn is_as_high_as(&self, page: Rect) -> bool {
        self.bottom <= page.bottom + EDGE_SLACK_PT && self.top >= page.top - EDGE_SLACK_PT
    }
}

#[derive(Clone, Copy)]
struct State {
    matrix: Matrix,
    clip: Rect,
    /// Text render mode 3, which draws nothing: the text layer a scanner adds.
    text_is_invisible: bool,
}

struct Walk<'r, 'd> {
    reader: &'r Reader<'d>,
    page: Rect,
    figures: Vec<Rect>,
    page_is_an_image: bool,
    shows_text: bool,
    /// The forms that are being walked through, each inside the one before.
    forms: Vec<&'d Stream>,
}

fn numbers(operands: &[Object]) -> Vec<f64> {
    operands
        .iter()
        .filter_map(|o| o.as_float().ok().map(f64::from))
        .collect()
}

fn operations(stream: &Stream) -> Vec<lopdf::content::Operation> {
    stream
        .get_plain_content()
        .ok()
        .and_then(|bytes| Content::decode(&bytes).ok())
        .map(|content| content.operations)
        .unwrap_or_default()
}

/// An image mask is a stencil for the current color, which is how some producers draw rules
/// and glyphs.
fn has_colors(image: &Dictionary) -> bool {
    ![b"ImageMask".as_slice(), b"IM"]
        .iter()
        .any(|key| image.get(key).and_then(Object::as_bool).unwrap_or(false))
}

impl<'d> Walk<'_, 'd> {
    fn xobject(&self, resources: Option<&'d Dictionary>, name: &Object) -> Option<&'d Stream> {
        self.reader
            .get(self.reader.dict(resources?, b"XObject")?, name.as_name().ok()?)?
            .as_stream()
            .ok()
    }

    fn is_form(&self, stream: &'d Stream) -> bool {
        self.reader
            .get(&stream.dict, b"Subtype")
            .and_then(|o| o.as_name().ok())
            == Some(b"Form")
    }

    /// Does `walk` inside a form, unless it is inside itself, which would take for ever.
    fn inside<T>(&mut self, form: &'d Stream, walk: impl FnOnce(&mut Self) -> T) -> Option<T> {
        let is_inside_itself = self.forms.iter().any(|outer| std::ptr::eq(*outer, form));
        if is_inside_itself || self.forms.len() == usize::from(MAX_TREE_DEPTH) {
            return None;
        }
        self.forms.push(form);
        let walked = walk(self);
        self.forms.pop();
        Some(walked)
    }

    fn draws_graphics(&mut self, form: &'d Stream) -> bool {
        let resources = self.reader.dict(&form.dict, b"Resources");
        operations(form).iter().any(|op| match op.operator.as_str() {
            "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "S" | "s" | "sh" | "BI" => true,
            "Do" => op
                .operands
                .first()
                .and_then(|name| self.xobject(resources, name))
                .is_some_and(|inner| {
                    !self.is_form(inner)
                        || self.inside(inner, |walk| walk.draws_graphics(inner)) == Some(true)
                }),
            _ => false,
        })
    }

    fn image(&mut self, state: &State, has_colors: bool) {
        let shown = state.matrix.rect([0.0, 0.0, 1.0, 1.0]).cut(state.clip);
        if shown.is_empty() {
            return;
        }
        if shown.is_as_wide_as(self.page) && shown.is_as_high_as(self.page) {
            self.page_is_an_image = true;
        } else if has_colors {
            self.figures.push(shown);
        }
    }

    fn form(
        &mut self,
        form: &'d Stream,
        state: &State,
        resources: Option<&'d Dictionary>,
    ) {
        let read = |key: &[u8]| {
            self.reader
                .get(&form.dict, key)
                .and_then(|o| self.reader.numbers(o))
        };
        let matrix = read(b"Matrix")
            .and_then(|n| Matrix::from(&n))
            .unwrap_or(Matrix::IDENTITY)
            .then(&state.matrix);
        let shown = match read(b"BBox").and_then(|n| <[f64; 4]>::try_from(n).ok()) {
            Some(bbox) => matrix.rect(bbox).cut(state.clip),
            None => state.clip,
        };
        if shown.is_empty() {
            return;
        }
        // A page taken whole from another document is one such form, and not a figure.
        if shown.is_as_wide_as(self.page) || shown.is_as_high_as(self.page) {
            let resources = self.reader.dict(&form.dict, b"Resources").or(resources);
            let state = State {
                matrix,
                clip: shown,
                ..*state
            };
            self.inside(form, |walk| walk.draw(&operations(form), state, resources));
        } else if self.inside(form, |walk| walk.draws_graphics(form)) == Some(true) {
            self.figures.push(shown);
        }
    }

    fn draw(
        &mut self,
        operations: &[lopdf::content::Operation],
        mut state: State,
        resources: Option<&'d Dictionary>,
    ) {
        let mut saved = Vec::new();
        let mut path = Rect::EMPTY;
        let mut path_clips = false;
        for op in operations {
            match op.operator.as_str() {
                "q" => saved.push(state),
                "Q" => state = saved.pop().unwrap_or(state),
                "cm" => {
                    if let Some(matrix) = Matrix::from(&numbers(&op.operands)) {
                        state.matrix = matrix.then(&state.matrix);
                    }
                }
                "m" | "l" | "c" | "v" | "y" => {
                    for point in numbers(&op.operands).chunks_exact(2) {
                        path = path.with(state.matrix.apply(point[0], point[1]));
                    }
                }
                "re" => {
                    if let [x, y, w, h] = numbers(&op.operands)[..] {
                        let rect = state.matrix.rect([x, y, x + w, y + h]);
                        path = path
                            .with((rect.left, rect.bottom))
                            .with((rect.right, rect.top));
                    }
                }
                "W" | "W*" => path_clips = true,
                "n" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "S" | "s" => {
                    if std::mem::take(&mut path_clips) {
                        state.clip = state.clip.cut(path);
                    }
                    path = Rect::EMPTY;
                }
                "Tr" => state.text_is_invisible = numbers(&op.operands) == [3.0],
                "Tj" | "TJ" | "'" | "\"" => self.shows_text |= !state.text_is_invisible,
                "BI" => {
                    // `Content` drops the dictionary of an inline image it cannot read.
                    let inline = op.operands.first().and_then(|o| o.as_stream().ok());
                    self.image(&state, inline.is_some_and(|image| has_colors(&image.dict)));
                }
                "Do" => {
                    let Some(object) = op
                        .operands
                        .first()
                        .and_then(|name| self.xobject(resources, name))
                    else {
                        continue;
                    };
                    if self.is_form(object) {
                        self.form(object, &state, resources);
                    } else {
                        self.image(&state, has_colors(&object.dict));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Every image, and every group of graphics placed as one form. A figure drawn line by line
/// on the page itself has no box of its own in the file and is not found.
pub(super) fn read(reader: &Reader<'_>) -> Vec<Figure> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    // Pages differ a thousandfold in what is drawn on them, so each thread takes the next one.
    let read_some = || {
        std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed))
            .take_while(|index| *index < reader.pages.len())
            .map(|index| (index, on_page(reader, index)))
            .collect::<Vec<_>>()
    };
    let mut pages = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..cores.div_ceil(2))
            .map(|_| scope.spawn(read_some))
            .collect();
        let read = |thread: ScopedJoinHandle<'_, Vec<_>>| match thread.join() {
            Ok(pages) => pages,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        threads.into_iter().flat_map(read).collect::<Vec<_>>()
    });
    pages.sort_by_key(|(index, _)| *index);
    pages.into_iter().flat_map(|(_, figures)| figures).collect()
}

fn on_page(reader: &Reader<'_>, index: usize) -> Vec<Figure> {
    let (Some(id), Some(frame)) = (reader.pages.get(index), reader.frames.get(index)) else {
        return Vec::new();
    };
    let page = Rect {
        left: frame.left,
        bottom: frame.bottom,
        right: frame.right,
        top: frame.top,
    };
    let mut walk = Walk {
        reader,
        page,
        figures: Vec::new(),
        page_is_an_image: false,
        shows_text: false,
        forms: Vec::new(),
    };
    let Ok(content) = Content::decode(&reader.doc.get_page_content(*id)) else {
        return Vec::new();
    };
    let state = State {
        matrix: Matrix::IDENTITY,
        clip: page,
        text_is_invisible: false,
    };
    let resources = reader
        .inherited(*id, b"Resources")
        .and_then(|o| o.as_dict().ok());
    walk.draw(&content.operations, state, resources);
    // A scan: every image on it is a piece of the page.
    if walk.page_is_an_image && !walk.shows_text {
        return Vec::new();
    }
    let figure = |r: Rect| Figure {
        page: index as i32 + 1,
        bounds: frame.bounds([r.left, r.bottom, r.right, r.top]),
    };
    walk.figures.into_iter().map(figure).collect()
}
