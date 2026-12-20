//! Deliberately narrow input contract for offline scenery and frame checks.
use crate::report;
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

struct Image {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}

impl Image {
    fn read(path: &Path) -> Result<Self, String> {
        const LIMIT: u64 = 3 * 4096 * 4096 + 64;
        let file = File::open(path).map_err(|e| e.to_string())?;
        if !file
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= LIMIT)
        {
            return Err("expected a regular P6 image up to 4096 square".into());
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Self::parse(bytes)
    }

    fn parse(mut bytes: Vec<u8>) -> Result<Self, String> {
        let bad = "expected P6 LF, width space height LF, 255 LF and exact RGB8 data";
        let mut parts = bytes.splitn(4, |b| *b == b'\n');
        if parts.next() != Some(b"P6".as_slice()) {
            return Err(bad.into());
        }
        let size = std::str::from_utf8(parts.next().ok_or(bad)?).map_err(|_| bad)?;
        let (w, h) = size.split_once(' ').ok_or(bad)?;
        let dim = |s: &str| {
            s.parse::<usize>()
                .ok()
                .filter(|v| (1..=4096).contains(v))
                .ok_or(bad)
        };
        let (w, h) = (dim(w)?, dim(h)?);
        if parts.next() != Some(b"255".as_slice())
            || parts
                .next()
                .is_none_or(|p| p.len() != 3 * w * h || bytes.len() - p.len() > 64)
        {
            return Err(bad.into());
        }
        bytes.drain(..bytes.len() - 3 * w * h);
        Ok(Self {
            w,
            h,
            pixels: bytes,
        })
    }

    fn half(&self) -> Self {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut pixels = Vec::with_capacity(3 * w * h);
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    let mut sum = 0.;
                    for j in 0..2 {
                        for i in 0..2 {
                            let index =
                                (2 * y + j).min(self.h - 1) * self.w + (2 * x + i).min(self.w - 1);
                            let s = f64::from(self.pixels[3 * index + c]) / 255.;
                            sum += if s <= 0.04045 {
                                s / 12.92
                            } else {
                                ((s + 0.055) / 1.055).powf(2.4)
                            };
                        }
                    }
                    let l = sum / 4.;
                    let s = if l <= 0.0031308 {
                        12.92 * l
                    } else {
                        1.055 * l.powf(1. / 2.4) - 0.055
                    };
                    pixels.push((255. * s).round() as u8);
                }
            }
        }
        Self { w, h, pixels }
    }
}

pub fn texture(source: &Path, out: &Path) -> Result<Value, String> {
    let mut image = Image::read(source)?;
    if !image.w.is_power_of_two()
        || !image.h.is_power_of_two()
        || image.w.max(image.h) > 2048
        || image.w.max(image.h) < 2
    {
        return Err("expected power-of-two dimensions up to 2048, larger than 1x1".into());
    }
    let mut pack = json!({"schema_version":1,"role":"opaque-srgb-scenery","source_px":[image.w,image.h],"format":"RGB8","filter":"linear light box","rollback":"discard this unmounted file"});
    let mut levels = Vec::new();
    image = image.half();
    loop {
        let next = if image.w > 1 || image.h > 1 {
            Some(image.half())
        } else {
            None
        };
        levels.push((image.w, image.h, image.pixels));
        let Some(smaller) = next else { break };
        image = smaller;
    }
    pack["levels"] = json!(levels.len());
    report::save(out, &(&pack, levels))?;
    Ok(pack)
}

pub fn visual(a: &Path, b: &Path) -> Result<Value, String> {
    let (a, b) = (Image::read(a)?, Image::read(b)?);
    if (a.w, a.h) != (b.w, b.h) {
        return Err("output dimensions differ".into());
    }
    let mut total = 0u64;
    let mut changed = 0;
    let mut peak = 0;
    let mut bounds = [a.w, a.h, 0, 0];
    for (i, (x, y)) in a
        .pixels
        .as_chunks::<3>()
        .0
        .iter()
        .zip(b.pixels.as_chunks::<3>().0.iter())
        .enumerate()
    {
        if x == y {
            continue;
        }
        changed += 1;
        let (u, v) = (i % a.w, i / a.w);
        bounds = [
            bounds[0].min(u),
            bounds[1].min(v),
            bounds[2].max(u),
            bounds[3].max(v),
        ];
        for (&s, &t) in x.iter().zip(y) {
            let d = s.abs_diff(t);
            peak = peak.max(d);
            total += u64::from(d);
        }
    }
    Ok(
        json!({"dimensions":[a.w,a.h],"changed_pixels":changed,"inclusive_bounds":(changed>0).then_some(bounds),
    "peak_channel_error":peak,"mean_abs_channel_error":total as f64/a.pixels.len() as f64,
    "review":"Unmasked RGB difference only. Check UI, silhouettes and motion manually."}),
    )
}

/// Compare changes in RGB error over time. Constant bias cancels.
/// Hold only one signed residual and the current pair of RGB images.
pub fn motion(a: &Path, b: &Path, frames: u32) -> Result<Value, String> {
    if !(2..=120).contains(&frames) {
        return Err("expected 2-120 matched frames".into());
    }
    let mut previous = Vec::new();
    let mut size = None;
    let mut transitions = Vec::new();
    for frame in 0..frames {
        let name = format!("{frame:04}.ppm");
        let left = Image::read(&a.join(&name)).map_err(|e| format!("baseline {name}: {e}"))?;
        let right = Image::read(&b.join(&name)).map_err(|e| format!("candidate {name}: {e}"))?;
        let dims = (left.w, left.h);
        if dims != (right.w, right.h) || *size.get_or_insert(dims) != dims {
            return Err(format!("dimensions changed at {name}"));
        }
        if frame == 0 {
            previous.resize(left.pixels.len(), 0i16);
        }
        let mut sum = 0u64;
        let mut peak = 0;
        for ((old, x), y) in previous.iter_mut().zip(left.pixels).zip(right.pixels) {
            let delta = i16::from(y) - i16::from(x);
            let change = delta.abs_diff(*old);
            peak = peak.max(change);
            sum += u64::from(change);
            *old = delta;
        }
        if frame > 0 {
            transitions.push(
                json!({"to_frame":frame,"peak":peak,"mean":sum as f64/previous.len() as f64}),
            );
        }
    }
    Ok(
        json!({"dimensions":size,"absolute_rgb_residual_changes":transitions,
        "review":"Inspect peaks for flicker or popping. Misalignment also produces peaks. Check static defects separately."}),
    )
}

#[test]
fn linear_filter_and_header() {
    let img = Image::parse(b"P6\n2 1\n255\n\0\0\0\xff\xff\xff".to_vec()).unwrap();
    assert_eq!(img.half().pixels, [188; 3]);
    assert!(Image::parse(b"P6\n2 1\n255\nabc".to_vec()).is_err());
}
