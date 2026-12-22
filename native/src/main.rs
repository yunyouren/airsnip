// SPDX-License-Identifier: GPL-3.0-only
//! OCR-15. Isolated local inference. No network, shell, or clipboard.
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn main() {
    if run().is_err() {
        println!("{{\"error\":\"Inference\"}}");
    }
}
fn run() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--ocr") {
        return ocr::serve();
    }
    let mut input = io::stdin().lock();
    let mut line = String::new();
    input.read_line(&mut line)?;
    let req: Value = serde_json::from_str(&line)?;
    let mut blob = vec![];
    let text = req["text"].as_str().unwrap_or_default();
    let meta = match req["op"].as_str() {
        Some("preview") => {
            blob = preview(text)?;
            json!({})
        }
        Some("formula") => {
            let len = req["lengths"][0].as_u64().ok_or("length")?;
            if len > 260_000_000 {
                return Err("large".into());
            }
            let mut bytes = vec![0; len as usize];
            input.read_exact(&mut bytes)?;
            let tex = formula::read(&bytes)?;
            blob = preview(&tex).unwrap_or_default();
            json!({"text":tex})
        }
        Some("translate") => json!({"text":translate::run(text,req["to_zh"]==true)?}),
        _ => return Err("operation".into()),
    };
    let mut out = io::stdout().lock();
    writeln!(out, "{meta}")?;
    out.write_all(&blob)?;
    Ok(())
}
fn preview(raw: &str) -> Result<Vec<u8>> {
    use latex_rust::{MathFont, PngOptions, latex_to_png};
    let mut s = raw.trim().trim_matches('$').trim();
    if (s.starts_with("\\(") && s.ends_with("\\)")) || (s.starts_with("\\[") && s.ends_with("\\]")) {
        s = &s[2..s.len() - 2]
    }
    if s.is_empty() || s.chars().count() > 1200 || s.contains('$') {
        return Err("invalid".into());
    }
    let mut opt = PngOptions::new();
    opt.display = true;
    let bytes = latex_to_png(s, &MathFont::stix_two_math()?, &opt)?;
    let im = image::load_from_memory(&bytes)?.into_rgba8();
    let mut canvas = image::RgbaImage::from_pixel(im.width() + 16, im.height() + 16, image::Rgba([255; 4]));
    image::imageops::overlay(&mut canvas, &im, 8, 8);
    let mut png = io::Cursor::new(vec![]);
    canvas.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}
mod formula;
mod ocr;
mod translate;
