// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. CPU PP-OCRv4 for horizontal desktop text; reuse sessions until parent exits.
use super::{Result, Value, json};
use image::{
    RgbImage,
    imageops::{self, FilterType},
};
use ort::{session::Session, value::Tensor};
use std::io::{Read, Write};

pub fn serve() -> Result<()> {
    let env = ort::init_from(std::env::current_exe()?.with_file_name("onnxruntime.dll"))?.build()?;
    let load = |name: &str| -> Result<Session> {
        Ok(Session::builder(&env)?
            .with_intra_threads(4)?
            .commit_from_file(format!("models/ocr/ch_PP-OCRv4_{name}_infer.onnx"))?)
    };
    let mut det = load("det")?;
    let mut rec = load("rec")?;
    let vocab = std::fs::read_to_string("models/ocr/keys.txt")?;
    let mut keys = vec![""];
    keys.extend(vocab.lines());
    keys.push(" ");
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    writeln!(out, "OCR init completed.")?;
    out.flush()?;
    let mut len = [0; 4];
    while input.read_exact(&mut len).is_ok() {
        let n = u32::from_le_bytes(len);
        if n > 260_000_000 {
            break;
        }
        let mut buf = vec![0; n as usize];
        input.read_exact(&mut buf)?;
        let data = read(&mut det, &mut rec, &buf, &keys).unwrap_or_default();
        writeln!(out, "{}", json!({"code":if data.is_empty(){101}else{100},"data":data}))?;
        out.flush()?;
    }
    Ok(())
}
fn tensor(im: &RgbImage, det: bool) -> Result<Tensor<f32>> {
    let mut values = Vec::with_capacity(im.as_raw().len());
    for k in 0..3 {
        let (mu, sigma) = if det {
            ([0.485, 0.456, 0.406][k], [0.229, 0.224, 0.225][k])
        } else {
            (0.5, 0.5)
        };
        values.extend(im.pixels().map(|p| (p[2 - k] as f32 / 255. - mu) / sigma));
    }
    Ok(Tensor::from_array((
        [1, 3, im.height() as usize, im.width() as usize],
        values,
    ))?)
}
#[derive(Clone, Copy)]
struct Rect {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}
fn regions(map: &[f32], w: usize, h: usize, sx: f32, sy: f32) -> Vec<Rect> {
    let mut mask = map.iter().map(|&v| v > 0.3).collect::<Vec<_>>();
    let mut boxes = vec![];
    let mut queue = vec![];
    for seed in 0..w * h {
        if !mask[seed] {
            continue;
        }
        mask[seed] = false;
        queue.push(seed);
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        let (mut score, mut n) = (0f32, 0usize);
        while let Some(k) = queue.pop() {
            let (x, y) = (k % w, k / w);
            l = l.min(x);
            t = t.min(y);
            r = r.max(x + 1);
            b = b.max(y + 1);
            score += map[k];
            n += 1;
            for v in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for u in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let next = v * w + u;
                    if mask[next] {
                        mask[next] = false;
                        queue.push(next);
                    }
                }
            }
        }
        if r - l < 3 || b - t < 3 || score < 0.55 * n as f32 {
            continue;
        }
        let margin = ((r - l) * (b - t)) as f32 * 0.75 / (r - l + b - t) as f32;
        boxes.push(Rect {
            left: ((l as f32 - margin) * sx).round() as u32,
            top: ((t as f32 - margin) * sy).round() as u32,
            right: ((r as f32 + margin).min(w as f32) * sx).round() as u32,
            bottom: ((b as f32 + margin).min(h as f32) * sy).round() as u32,
        });
    }
    boxes.sort_by_key(|b| b.top);
    let mut remaining = &mut boxes[..];
    while let Some(first) = remaining.first() {
        let end = first.top + (first.bottom - first.top) * 2 / 5;
        let n = remaining.partition_point(|b| b.top <= end);
        remaining[..n].sort_by_key(|b| b.left);
        remaining = &mut remaining[n..];
    }
    boxes
}
fn read(det: &mut Session, rec: &mut Session, buf: &[u8], keys: &[&str]) -> Result<Vec<Value>> {
    let im = image::load_from_memory(buf)?.into_rgb8();
    let (iw, ih) = im.dimensions();
    let scale = (1440. / iw.max(ih) as f32).min(1.);
    let side = |x: u32| ((x as f32 * scale / 32.).round().max(1.) as u32) * 32;
    let (w, h) = (side(iw), side(ih));
    let input = imageops::resize(&im, w, h, FilterType::Triangle);
    let out = det.run(ort::inputs![tensor(&input, true)?])?;
    let (_, map) = out[0].try_extract_tensor::<f32>()?;
    if map.len() != (w * h) as usize {
        return Err("shape".into());
    }
    let regions = regions(map, w as usize, h as usize, iw as f32 / w as f32, ih as f32 / h as f32);
    let mut result = vec![];
    for Rect {
        left: l,
        top: t,
        right: r,
        bottom: b,
    } in regions
    {
        if r <= l || b <= t || r > iw || b > ih {
            continue;
        }
        let crop = imageops::crop_imm(&im, l, t, r - l, b - t).to_image();
        let width = (48. * (r - l) as f32 / (b - t) as f32).ceil().clamp(8., 4096.) as u32;
        let resized = imageops::resize(&crop, width, 48, FilterType::Triangle);
        let mut input = RgbImage::from_pixel(width.max(320), 48, image::Rgb([128; 3]));
        imageops::replace(&mut input, &resized, 0, 0);
        let out = rec.run(ort::inputs![tensor(&input, false)?])?;
        let (shape, data) = out[0].try_extract_tensor::<f32>()?;
        if shape.last().copied() != Some(keys.len() as i64) {
            return Err("vocab".into());
        }
        let (mut last, mut score, mut n) = (0usize, 0f32, 0);
        let mut text = String::new();
        for row in data.chunks_exact(keys.len()) {
            let id = row.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
            if id != 0 && id != last {
                text.push_str(keys[id]);
                score += row[id];
                n += 1;
            }
            last = id;
        }
        if n > 0 && score >= 0.5 * n as f32 {
            result.push(json!({"text":text,"box":[[l,t],[r,t],[r,b],[l,b]]}));
        }
    }
    Ok(result)
}
