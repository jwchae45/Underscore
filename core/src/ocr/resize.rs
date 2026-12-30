//! Resizes pictures in shades of gray, to the same pixels as `image::imageops::resize`.

use image::GrayImage;

pub(super) struct Filter {
    /// How far it reaches to each side, in pixels of the smaller picture.
    reach: f32,
    weight: fn(f32) -> f32,
}

pub(super) const TRIANGLE: Filter = Filter {
    reach: 1.0,
    weight: |x| match x.abs() {
        x if x < 1.0 => 1.0 - x,
        _ => 0.0,
    },
};

pub(super) const CATMULL_ROM: Filter = Filter {
    reach: 2.0,
    weight: |x| {
        let cubic = match x.abs() {
            x if x < 1.0 => 9.0 * x.powi(3) - 15.0 * x.powi(2) + 6.0,
            x if x < 2.0 => -3.0 * x.powi(3) + 15.0 * x.powi(2) - 24.0 * x + 12.0,
            _ => 0.0,
        };
        cubic / 6.0
    },
};

/// Which pixels a pixel of the new picture is made of: the first, and how much of each from it on.
type Parts = (usize, Vec<f32>);

fn parts(from: u32, to: u32, filter: &Filter) -> Vec<Parts> {
    let ratio = from as f32 / to as f32;
    let spread = ratio.max(1.0);
    let reach = filter.reach * spread;
    let one = |at: u32| {
        let center = (at as f32 + 0.5) * ratio;
        let first = ((center - reach).floor() as i64).clamp(0, i64::from(from) - 1);
        let end = ((center + reach).ceil() as i64).clamp(first + 1, i64::from(from));
        let center = center - 0.5;
        let weights = (first..end).map(|i| (filter.weight)((i as f32 - center) / spread));
        let mut weights: Vec<f32> = weights.collect();
        let sum = weights.iter().fold(0.0, |sum, weight| sum + weight);
        weights.iter_mut().for_each(|weight| *weight /= sum);
        (first as usize, weights)
    };
    (0..to).map(one).collect()
}

/// `f32::round` for what is not negative. It is a call for each pixel on most processors.
fn rounded(shade: f32) -> u8 {
    let whole = shade as u8;
    whole + u8::from(shade - f32::from(whole) >= 0.5)
}

pub(super) fn resize(picture: &GrayImage, width: u32, height: u32, filter: &Filter) -> GrayImage {
    let (w, h) = picture.dimensions();
    if (w, h) == (width, height) || w == 0 || h == 0 {
        let mut same = GrayImage::new(width, height);
        image::imageops::replace(&mut same, picture, 0, 0);
        return same;
    }
    let (across, down) = (parts(w, width, filter), parts(h, height, filter));
    let length = w as usize;
    let mut row = vec![0.0_f32; length];
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for (first, weights) in &down {
        row.fill(0.0);
        let rows = picture.as_raw()[first * length..].chunks_exact(length);
        for (weight, from) in weights.iter().zip(rows) {
            let sums = row.iter_mut().zip(from);
            sums.for_each(|(sum, shade)| *sum += f32::from(*shade) * weight);
        }
        pixels.extend(across.iter().map(|(first, weights)| {
            let shades = row[*first..].iter().zip(weights);
            let shade = shades.fold(0.0, |sum, (shade, weight)| sum + shade * weight);
            rounded(shade.clamp(0.0, 255.0))
        }));
    }
    GrayImage::from_raw(width, height, pixels).unwrap_or_default()
}
