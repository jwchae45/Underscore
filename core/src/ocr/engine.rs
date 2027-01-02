//! Finds the printed lines in the picture of a page and reads their letters, as PP-OCR does.

use super::behind::Behind;
use super::correction::{letter_of, likeliest, places, step_of, LetterModel, Step};
use super::gpu::{self, Gpu};
use super::model::{Folders, OcrModel};
use super::resize::{resize, TRIANGLE};
use super::speed::First;
use crate::error::CoreError;
use half::f16;
use half::slice::HalfFloatSliceExt;
use image::{GrayImage, Luma};
use ort::environment::Environment;
use ort::ep::CPU;
use ort::session::builder::{AutoDevicePolicy, SessionBuilder};
use ort::session::Session;
use ort::value::{DynValue, Tensor, TensorElementType};
use std::path::Path;
use std::sync::OnceLock;

type Point = (f32, f32);
/// Clockwise from where the text begins.
pub(super) type Corners = [Point; 4];

/// A letter, and where it begins and ends in its line, as parts of the length.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Letter(pub char, pub f32, pub f32, pub f32);

pub(super) struct Line {
    pub corners: Corners,
    /// Each with how sure the model is of it, up to 1.
    pub letters: Vec<Letter>,
    /// The likeliest letters next to what is usual in papers, `None` with a model that is not
    /// corrected.
    pub corrected: Option<Vec<Letter>>,
}

/// A line that is read, and what the network held possible in it.
struct Seen {
    corners: Corners,
    letters: Vec<Letter>,
    steps: Vec<Step>,
    /// The length of a step as a part of the line.
    step: f32,
}

/// The longer side of the picture that lines are looked for in.
const LOOKED_AT: f32 = 2000.0;
/// The picture is scaled to a multiple of this, which the network needs.
const STEP: f32 = 32.0;
// The values the models were published with.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
const IS_PRINT: f32 = 0.2;
const IS_LINE: f32 = 0.4;
const GROWTH: f32 = 1.4;
pub(super) const LINE_HEIGHT: usize = 48;
const SHORTEST: usize = 320;
const AT_ONCE: usize = 6;
/// A box this much higher than wide holds a line that runs up or down.
const UPRIGHT: f32 = 1.5;

static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();

pub(super) fn failed(e: impl std::fmt::Display) -> CoreError {
    CoreError::Ocr(e.to_string())
}

/// The runtime, which is loaded the first time it is asked for.
pub(super) fn environment(folders: &Folders) -> Result<&'static Environment, CoreError> {
    let runtime = folders.shipped(&library_name("onnxruntime"))?;
    let start = || {
        let builder = ort::init_from(runtime).map_err(|e| e.to_string())?;
        let environment = builder.with_telemetry(false).build();
        environment.map_err(|e| e.to_string())
    };
    ENVIRONMENT.get_or_init(start).as_ref().map_err(failed)
}

pub(super) enum Threads {
    /// As many as there are cores.
    All,
    Some(usize),
    /// On half of the cores, and on these only while nothing else needs them.
    Behind,
}

pub(super) fn open(
    environment: &Environment,
    model: &Path,
    gpu: Option<&Gpu>,
    threads: Threads,
) -> Result<Session, CoreError> {
    let mut builder = builder(environment, gpu, threads)?;
    builder.commit_from_file(model).map_err(failed)
}

/// Opens the graph of a model that names files in `folder`.
pub(super) fn open_graph(
    environment: &Environment,
    graph: &[u8],
    folder: &Path,
    threads: Threads,
) -> Result<Session, CoreError> {
    let folder = folder.to_string_lossy();
    let mut builder = builder(environment, None, threads)?
        .with_config_entry(
            "session.model_external_initializers_file_folder_path",
            folder,
        )
        .map_err(failed)?;
    builder.commit_from_memory(graph).map_err(failed)
}

fn builder(
    environment: &Environment,
    gpu: Option<&Gpu>,
    threads: Threads,
) -> Result<SessionBuilder, CoreError> {
    // The pool of the runtime keeps more than twice the memory for a tenth of the time.
    let processor = CPU::default().with_arena_allocator(false).build();
    let count = match threads {
        Threads::All => 0,
        Threads::Some(count) => count,
        Threads::Behind => std::thread::available_parallelism()
            .map_or(1, usize::from)
            .div_ceil(2),
    };
    let builder = Session::builder(environment)
        .map_err(failed)?
        // Left to itself it takes CoreML on macOS, which keeps gigabytes and fails on some models.
        .with_auto_device(AutoDevicePolicy::PreferCPU)
        .map_err(failed)?
        .with_memory_pattern(false)
        .map_err(failed)?
        .with_intra_op_spinning(false)
        .map_err(failed)?
        .with_intra_threads(count)
        .map_err(failed)?
        .with_execution_providers([processor])
        .map_err(failed)?;
    let builder = match threads {
        Threads::Behind => builder.with_thread_manager(Behind).map_err(failed)?,
        _ => builder,
    };
    match gpu {
        Some(gpu) => gpu::put_on(builder, environment, gpu),
        None => Ok(builder),
    }
}

/// What a model that writes keeps of the tokens before, for each layer.
pub(super) const PAST: &str = "past_key_values.";

/// What such a model is given before the first token, by the names after [`PAST`].
/// Some models leave open how long the vectors are too, which is `length` then.
pub(super) fn nothing_kept(
    model: &Session,
    length: Option<usize>,
) -> Result<Vec<(String, DynValue)>, CoreError> {
    let mut kept = Vec::new();
    for input in model.inputs() {
        let Some(name) = input.name().strip_prefix(PAST) else {
            continue;
        };
        let shape = input.dtype().tensor_shape().map(|shape| shape.to_vec());
        let shape = shape.unwrap_or_default().into_iter().enumerate();
        // What is open is how many texts there are, first, and how many tokens.
        let shape: Vec<usize> = shape
            .map(|(at, known)| match (usize::try_from(known), at) {
                (Ok(known), _) => known,
                (_, 0) => 1,
                (_, 3) => length.unwrap_or(0),
                _ => 0,
            })
            .collect();
        let allocator = model.allocator();
        let empty = match input.dtype().tensor_type() {
            Some(TensorElementType::Float16) => {
                Tensor::<f16>::new(allocator, shape).map(|empty| empty.into_dyn())
            }
            _ => Tensor::<f32>::new(allocator, shape).map(|empty| empty.into_dyn()),
        };
        kept.push((name.to_owned(), empty.map_err(failed)?));
    }
    Ok(kept)
}

/// The numbers of a tensor of whole or half precision.
pub(super) fn numbers_of(value: &DynValue) -> Result<Vec<f32>, CoreError> {
    if let Ok((_, numbers)) = value.try_extract_tensor::<f32>() {
        return Ok(numbers.to_vec());
    }
    let (_, numbers) = value.try_extract_tensor::<f16>().map_err(failed)?;
    // One by one each asks again what the processor can do.
    Ok(numbers.to_f32_vec())
}

pub(super) fn library_name(name: &str) -> String {
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    format!("{DLL_PREFIX}{name}{DLL_SUFFIX}")
}

fn distance(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn between(a: Point, b: Point, part: f32) -> Point {
    (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
}

/// The point at a part of the way along a line and a part of the way down it.
pub(super) fn within(q: &Corners, along: f32, down: f32) -> Point {
    between(between(q[0], q[3], down), between(q[1], q[2], down), along)
}

/// The corners of a box from the top left on.
fn from_top_left(mut p: [Point; 4]) -> Corners {
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (top_left, bottom_left) = match p[0].1 < p[1].1 {
        true => (p[0], p[1]),
        false => (p[1], p[0]),
    };
    let (top_right, bottom_right) = match p[2].1 < p[3].1 {
        true => (p[2], p[3]),
        false => (p[3], p[2]),
    };
    [top_left, top_right, bottom_right, bottom_left]
}

/// How dark a place between pixels is.
fn shade(picture: &GrayImage, (x, y): Point) -> f32 {
    // Without the call that `f32::floor` is on most processors.
    let floor = |x: f32| {
        let whole = x as i32 as f32;
        whole - f32::from(u8::from(whole > x))
    };
    let (left, top) = (floor(x), floor(y));
    let (dx, dy) = (x - left, y - top);
    let at = |x: f32, y: f32| {
        let x = (x.max(0.0) as u32).min(picture.width() - 1);
        let y = (y.max(0.0) as u32).min(picture.height() - 1);
        picture.get_pixel(x, y)[0] as f32
    };
    let upper = at(left, top) * (1.0 - dx) + at(left + 1.0, top) * dx;
    let lower = at(left, top + 1.0) * (1.0 - dx) + at(left + 1.0, top + 1.0) * dx;
    upper * (1.0 - dy) + lower * dy
}

fn ratio(corners: &Corners) -> f32 {
    distance(corners[0], corners[1]) / distance(corners[0], corners[3]).max(1.0)
}

/// Where the letters of a line can begin. The picture of an upright line does not say whether it is
/// read upwards or downwards.
fn ways_to_read(q: Corners) -> Vec<Corners> {
    match ratio(&q) * UPRIGHT <= 1.0 {
        true => vec![q, [q[1], q[2], q[3], q[0]], [q[3], q[0], q[1], q[2]]],
        false => vec![q],
    }
}

pub(super) struct Engine {
    lines: Session,
    letters: Session,
    alphabet: Vec<char>,
    usual: Option<LetterModel>,
}

impl Engine {
    /// Works on the processor without a GPU, and when the machine does not have that one.
    pub fn open(
        folders: &Folders,
        model: OcrModel,
        gpu: Option<&Gpu>,
    ) -> Result<Engine, CoreError> {
        let environment = environment(folders)?;
        let gpu = match gpu {
            Some(gpu) if gpu::all(folders)?.contains(gpu) => Some(gpu),
            _ => None,
        };
        let (letters, alphabet) = folders.letters(model)?;
        Ok(Engine {
            lines: open(
                environment,
                &folders.find(model.lines())?,
                gpu,
                Threads::All,
            )?,
            letters: open(environment, &letters, gpu, Threads::All)?,
            alphabet: alphabet.chars().collect(),
            usual: model.is_corrected().then(LetterModel::open).transpose()?,
        })
    }

    pub fn read(&mut self, picture: &GrayImage, first: &First) -> Result<Vec<Line>, CoreError> {
        let lines = self.look(picture, first)?.into_iter();
        let lines = lines.filter(|line| !line.letters.is_empty());
        Ok(lines.map(|line| self.corrected(line)).collect())
    }

    /// The lines with what this model takes them for, and each in a picture of its own, for
    /// somebody else to read.
    pub fn cut(&mut self, picture: &GrayImage) -> Result<Vec<(Line, GrayImage)>, CoreError> {
        let cut = |line: Seen| {
            let q = line.corners;
            let side = |a, b| (distance(a, b).round() as u32).max(1);
            let (width, height) = (side(q[0], q[1]), side(q[0], q[3]));
            let own = GrayImage::from_fn(width, height, |x, y| {
                let part = |at: u32, of: u32| (at as f32 + 0.5) / of as f32;
                let (px, py) = within(&q, part(x, width), part(y, height));
                Luma([shade(picture, (px - 0.5, py - 0.5)).round() as u8])
            });
            let line = Line {
                corners: q,
                letters: line.letters,
                corrected: None,
            };
            (line, own)
        };
        let lines = self.look(picture, &First::default())?;
        Ok(lines.into_iter().map(cut).collect())
    }

    /// Every line in the way it is read best.
    fn look(&mut self, picture: &GrayImage, first: &First) -> Result<Vec<Seen>, CoreError> {
        let found = self.find_lines(picture)?;
        let ways: Vec<(usize, Corners)> = (found.into_iter().enumerate())
            .flat_map(|(line, q)| ways_to_read(q).into_iter().map(move |way| (line, way)))
            .collect();
        let mut read = self.read_letters(picture, &ways, first)?;
        // Of the ways to read a line the one the model is surest of.
        let sure = |line: &Seen| {
            let all: f32 = line.letters.iter().map(|letter| letter.3).sum();
            all / line.letters.len().max(1) as f32
        };
        read.sort_by(|a, b| (a.0.cmp(&b.0)).then(sure(&b.1).total_cmp(&sure(&a.1))));
        read.dedup_by_key(|(line, _)| *line);
        Ok(read.into_iter().map(|(_, line)| line).collect())
    }

    fn corrected(&mut self, line: Seen) -> Line {
        let Seen {
            corners,
            letters,
            steps,
            step,
        } = line;
        let corrected = self.usual.as_mut().map(|usual| {
            let text = likeliest(&steps, &self.alphabet, usual);
            let places = places(&steps, &text).into_iter().zip(&text);
            let centers = places.map(|((at, sure), class)| {
                (
                    letter_of(&self.alphabet, *class),
                    (at as f32 + 0.5) * step,
                    sure,
                )
            });
            laid_out(&centers.collect::<Vec<_>>())
        });
        Line {
            corners,
            letters,
            corrected,
        }
    }

    fn find_lines(&mut self, picture: &GrayImage) -> Result<Vec<Corners>, CoreError> {
        let (width, height) = picture.dimensions();
        let scale = (LOOKED_AT / width.max(height) as f32).min(1.0);
        let side = |length: u32| ((length as f32 * scale / STEP).round() * STEP).max(STEP) as u32;
        let (w, h) = (side(width), side(height));
        let small = resize(picture, w, h, &TRIANGLE);
        let mut input = Vec::with_capacity(3 * small.len());
        for (mean, spread) in MEAN.into_iter().zip(SPREAD) {
            let shades = small
                .pixels()
                .map(|p| (p[0] as f32 / 255.0 - mean) / spread);
            input.extend(shades);
        }
        let input = Tensor::from_array(([1, 3, h as usize, w as usize], input)).map_err(failed)?;
        let output = self.lines.run(ort::inputs!["x" => input]).map_err(failed)?;
        let (_, print) = output[0].try_extract_tensor::<f32>().map_err(failed)?;
        let print_at = |(x, y): Point| {
            let x = (x.max(0.0) as u32).min(w - 1);
            let y = (y.max(0.0) as u32).min(h - 1);
            print[(y * w + x) as usize]
        };
        let is_print = GrayImage::from_fn(w, h, |x, y| {
            Luma([u8::from(print[(y * w + x) as usize] > IS_PRINT) * 255])
        });
        let mut found = Vec::new();
        for contour in imageproc::contours::find_contours::<i32>(&is_print) {
            // Fewer points have no box around them.
            if contour.points.len() < 4 {
                continue;
            }
            let q = imageproc::geometry::min_area_rect(&contour.points);
            let q = from_top_left(q.map(|p| (p.x as f32, p.y as f32)));
            let (long, high) = (distance(q[0], q[1]), distance(q[0], q[3]));
            if long.min(high) < 3.0 {
                continue;
            }
            let (across, down) = (long as usize, high as usize);
            let places = (0..=across).flat_map(|i| (0..=down).map(move |j| (i, j)));
            let sum: f32 = places
                .map(|(i, j)| {
                    print_at(within(&q, i as f32 / across as f32, j as f32 / down as f32))
                })
                .sum();
            if sum / (((across + 1) * (down + 1)) as f32) < IS_LINE {
                continue;
            }
            // The network marks the core of a line, which is grown to the whole of it.
            let by = long * high * GROWTH / (2.0 * (long + high));
            let (along, below) = (by / long, by / high);
            let grown = [
                (-along, -below),
                (1.0 + along, -below),
                (1.0 + along, 1.0 + below),
                (-along, 1.0 + below),
            ];
            let (sx, sy) = (width as f32 / w as f32, height as f32 / h as f32);
            found.push(grown.map(|(u, v)| {
                let (x, y) = within(&q, u, v);
                (
                    (x * sx).clamp(0.0, width as f32),
                    (y * sy).clamp(0.0, height as f32),
                )
            }));
        }
        Ok(found)
    }

    fn read_letters(
        &mut self,
        picture: &GrayImage,
        ways: &[(usize, Corners)],
        first: &First,
    ) -> Result<Vec<(usize, Seen)>, CoreError> {
        // Lines of about the same length go together, as the shorter ones are filled up.
        let mut ways: Vec<&(usize, Corners)> = ways.iter().collect();
        ways.sort_by(|a, b| ratio(&a.1).total_cmp(&ratio(&b.1)));
        let mut read = Vec::with_capacity(ways.len());
        for together in ways.chunks(AT_ONCE) {
            let widths: Vec<usize> = (together.iter())
                .map(|(_, q)| ((LINE_HEIGHT as f32 * ratio(q)).ceil() as usize).max(1))
                .collect();
            let full = widths.iter().copied().max().unwrap_or(0).max(SHORTEST);
            let plane = LINE_HEIGHT * full;
            let mut input = vec![0.0; together.len() * 3 * plane];
            for (n, (_, q)) in together.iter().enumerate() {
                let of_line = &mut input[n * 3 * plane..(n + 1) * 3 * plane];
                for y in 0..LINE_HEIGHT {
                    for x in 0..widths[n] {
                        let along = (x as f32 + 0.5) / widths[n] as f32;
                        let (px, py) = within(q, along, (y as f32 + 0.5) / LINE_HEIGHT as f32);
                        of_line[y * full + x] = shade(picture, (px - 0.5, py - 0.5)) / 127.5 - 1.0;
                    }
                }
                of_line.copy_within(..plane, plane);
                of_line.copy_within(..plane, 2 * plane);
            }
            let shape = [together.len(), 3, LINE_HEIGHT, full];
            let input = Tensor::from_array((shape, input)).map_err(failed)?;
            let output = self
                .letters
                .run(ort::inputs!["x" => input])
                .map_err(failed)?;
            let (shape, sure) = output[0].try_extract_tensor::<f32>().map_err(failed)?;
            let (steps, classes) = (shape[1] as usize, shape[2] as usize);
            if classes != self.alphabet.len() + 2 {
                let stated = self.alphabet.len();
                return Err(failed(format!(
                    "the model tells {classes} classes apart and its repository states {stated} letters"
                )));
            }
            for (n, (line, q)) in together.iter().enumerate() {
                let of_line = &sure[n * steps * classes..(n + 1) * steps * classes];
                let step = full as f32 / (steps * widths[n]) as f32;
                let mut seen = Seen {
                    corners: *q,
                    letters: Vec::new(),
                    steps: Vec::new(),
                    step,
                };
                seen.look(of_line, classes, &self.alphabet, self.usual.is_some());
                if !seen.letters.is_empty() {
                    first.is_here();
                }
                read.push((*line, seen));
            }
        }
        Ok(read)
    }
}

impl Seen {
    /// Takes the letters the network is surest of at each step. A letter that goes on over several
    /// steps counts once, and class 0 stands between letters.
    fn look(&mut self, sure: &[f32], classes: usize, alphabet: &[char], keeps_steps: bool) {
        let mut centers: Vec<(char, f32, f32)> = Vec::new();
        let mut last = 0;
        for (at, row) in sure.chunks_exact(classes).enumerate() {
            let sure = largest(row);
            let class = row.iter().position(|one| *one == sure).unwrap_or(0);
            if class != 0 && class != last {
                centers.push((
                    letter_of(alphabet, class),
                    (at as f32 + 0.5) * self.step,
                    sure,
                ));
            }
            last = class;
            if keeps_steps {
                self.steps.push(step_of(row, (class, sure)));
            }
        }
        self.letters = laid_out(&centers);
    }
}

/// In groups that the processor compares at once. There are thousands of classes at each step.
fn largest(numbers: &[f32]) -> f32 {
    let larger = |a: f32, b: f32| if b > a { b } else { a };
    let (groups, rest) = numbers.as_chunks::<8>();
    let mut most = [f32::MIN; 8];
    for group in groups {
        for (most, one) in most.iter_mut().zip(group) {
            *most = larger(*most, *one);
        }
    }
    most.iter().chain(rest).copied().fold(f32::MIN, larger)
}

/// A text of a line, with its letters where `seen` has the same ones. Nobody tells where the others
/// are, so they are spread evenly between those.
pub(super) fn placed(text: &str, seen: &[Letter]) -> Vec<Letter> {
    let text: Vec<char> = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    // How many letters the rest from a letter of each on has in common.
    let mut common = vec![vec![0_u32; seen.len() + 1]; text.len() + 1];
    for i in (0..text.len()).rev() {
        for j in (0..seen.len()).rev() {
            common[i][j] = match text[i] == seen[j].0 {
                true => common[i + 1][j + 1] + 1,
                false => common[i + 1][j].max(common[i][j + 1]),
            };
        }
    }
    let mut known: Vec<(usize, f32)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < text.len() && j < seen.len() {
        if text[i] == seen[j].0 {
            known.push((i, (seen[j].1 + seen[j].2) / 2.0));
            (i, j) = (i + 1, j + 1);
        } else if common[i + 1][j] >= common[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut centers: Vec<(char, f32, f32)> = Vec::with_capacity(text.len());
    let ends = known.iter().map(|known| Some(*known)).chain([None]);
    let mut before: Option<(usize, f32)> = None;
    for after in ends {
        let first = before.map_or(0, |(at, _)| at + 1);
        let last = after.map_or(text.len(), |(at, _)| at);
        // The edge of a line is half a letter from the middle of the next, a letter is a whole one.
        let (from, to) = (before.map_or(0.0, |b| b.1), after.map_or(1.0, |a| a.1));
        let lead = if before.is_some() { 1.0 } else { 0.5 };
        let trail = if after.is_some() { 1.0 } else { 0.5 };
        let steps = (last - first) as f32 - 1.0 + lead + trail;
        for (n, letter) in text[first..last].iter().enumerate() {
            centers.push((*letter, from + (to - from) * (n as f32 + lead) / steps, 1.0));
        }
        centers.extend(after.map(|(at, center)| (text[at], center, 1.0)));
        before = after;
    }
    laid_out(&centers)
}

/// Letters with their centers and how sure they are, each reaching half way to the next.
fn laid_out(centers: &[(char, f32, f32)]) -> Vec<Letter> {
    let half_way = |a: usize| (centers[a].1 + centers[a + 1].1) / 2.0;
    let is_blank = centers.iter().all(|(letter, ..)| letter.is_whitespace());
    let places = 0..if is_blank { 0 } else { centers.len() };
    places
        .map(|i| {
            let (letter, center, sure) = centers[i];
            let to = (i + 1 < centers.len()).then(|| half_way(i));
            let from = (i > 0).then(|| half_way(i - 1));
            // The first and the last letter reach as far out as they do inwards.
            let half = to.map(|to| to - center).or(from.map(|from| center - from));
            let half = half.unwrap_or(0.5);
            let from = from.unwrap_or(center - half).clamp(0.0, 1.0);
            let to = to.unwrap_or(center + half).clamp(0.0, 1.0);
            Letter(letter, from, to, sure)
        })
        .collect()
}
