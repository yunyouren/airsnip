// SPDX-License-Identifier: GPL-3.0-only
//! OCR-15. RapidLaTeXOCR model preprocessing and greedy autoregressive decoding.
use super::{Result, Value};
use image::{
    GrayImage, Luma,
    imageops::{self, FilterType},
};
use ort::{session::Session, value::Tensor};

fn pad(mut im: GrayImage) -> Result<GrayImage> {
    let low = *im.iter().min().ok_or("blank")?;
    let high = *im.iter().max().ok_or("blank")?;
    if low == high {
        return Err("blank".into());
    }
    let dark = im.iter().map(|&v| (v - low) as u64).sum::<u64>() * 2 < im.len() as u64 * (high - low) as u64;
    let (mut l, mut t, mut r, mut b) = (im.width(), im.height(), 0, 0);
    for (x, y, p) in im.enumerate_pixels_mut() {
        let v = if dark { high - p[0] } else { p[0] - low };
        p[0] = (v as u32 * 255 / (high - low) as u32) as u8;
        if p[0] < 128 {
            l = l.min(x);
            t = t.min(y);
            r = r.max(x + 1);
            b = b.max(y + 1)
        }
    }
    if l >= r || t >= b {
        return Err("blank".into());
    }
    let crop = imageops::crop_imm(&im, l, t, r - l, b - t).to_image();
    let mut out = GrayImage::from_pixel((r - l).next_multiple_of(32), (b - t).next_multiple_of(32), Luma([255]));
    imageops::replace(&mut out, &crop, 0, 0);
    Ok(out)
}
fn fit(im: GrayImage) -> GrayImage {
    let factor = (im.width() as f32 / 672.).max(im.height() as f32 / 192.);
    if factor <= 1. {
        return im;
    }
    let w = ((im.width() as f32 / factor) as u32).max(1);
    let h = ((im.height() as f32 / factor) as u32).max(1);
    let mut out = GrayImage::from_pixel(w.max(32), h.max(32), Luma([255]));
    imageops::replace(&mut out, &imageops::resize(&im, w, h, FilterType::Triangle), 0, 0);
    out
}
fn argmax(data: &[f32]) -> Result<usize> {
    Ok(data
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .ok_or("no scores")?
        .0)
}
fn prepare(im: GrayImage, model: &mut Session) -> Result<Tensor<f32>> {
    let base = fit(pad(im)?);
    let (mut w, mut h) = base.dimensions();
    let mut ratio = 1f32;
    for step in 0..10 {
        h = ((h as f32 * ratio) as u32).clamp(1, 4096);
        let filter = if ratio > 1. {
            FilterType::Triangle
        } else {
            FilterType::Lanczos3
        };
        let im = pad(fit(imageops::resize(&base, w, h, filter)))?;
        let (iw, ih) = im.dimensions();
        let values = im
            .iter()
            .map(|&v| (v as f32 / 255. - 0.7931) / 0.1738)
            .collect::<Vec<_>>();
        let x = Tensor::from_array(([1usize, 1, ih as usize, iw as usize], values))?;
        let out = model.run(ort::inputs![&x])?;
        w = (argmax(out[0].try_extract_tensor::<f32>()?.1)? as u32 + 1) * 32;
        if w == iw || step == 9 {
            return Ok(x);
        }
        ratio = w as f32 / iw as f32;
    }
    Err("size".into())
}
pub fn read(bytes: &[u8]) -> Result<String> {
    let env = ort::init_from(std::env::current_exe()?.with_file_name("onnxruntime.dll"))?.build()?;
    let load = |name: &str| -> Result<Session> {
        Ok(Session::builder(&env)?
            .with_intra_threads(4)?
            .commit_from_file(format!("models/formula/{name}.onnx"))?)
    };
    let x = prepare(
        image::load_from_memory(bytes)?.into_luma8(),
        &mut load("image_resizer")?,
    )?;
    let mut encoder = load("encoder")?;
    let encoded = encoder.run(ort::inputs![x])?;
    let mut decoder = load("decoder")?;
    let vocab: Value = serde_json::from_slice(&std::fs::read("models/formula/tokenizer.json")?)?;
    let mut map = std::collections::HashMap::new();
    for (s, id) in vocab["model"]["vocab"].as_object().ok_or("vocab")? {
        map.insert(id.as_u64().ok_or("id")? as usize, s);
    }
    let mut ids = vec![1i64];
    let mut tex = String::new();
    for _ in 0..512 {
        let n = ids.len();
        let seq = Tensor::from_array(([1usize, n], ids.clone()))?;
        let mask = Tensor::from_array(([1usize, n], vec![true; n]))?;
        let out = decoder.run(ort::inputs![seq, mask, &encoded[0]])?;
        let (shape, logits) = out[0].try_extract_tensor::<f32>()?;
        let size = *shape.last().ok_or("shape")? as usize;
        let id = argmax(&logits[logits.len() - size..])?;
        if id == 2 {
            break;
        }
        ids.push(id as i64);
        if id > 2 {
            tex.push_str(map.get(&id).ok_or("token")?);
        }
    }
    let mut clean = String::new();
    let spaced = tex.replace('Ġ', " ");
    let mut chars = spaced.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if c != ' '
            || clean.ends_with('\\')
            || clean.ends_with(|x: char| x.is_ascii_alphabetic()) && chars.peek().is_some_and(char::is_ascii_alphabetic)
        {
            clean.push(c);
        }
    }
    Ok(clean)
}
