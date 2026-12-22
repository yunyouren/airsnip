// SPDX-License-Identifier: GPL-3.0-only
//! 在专用线程上优先调用本地 PaddleOCR，失败时使用系统 OCR。图像只在内存中处理。
pub(crate) use super::paddle::original;
use crate::i18n::studio::L;
use serde_json::{Value, json};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

#[cfg(test)]
fn recognize(image: tiny_skia::Pixmap, english: bool) -> Result<String, String> {
    detailed(&image, english, &mut serde_json::Value::Null)
}
pub(crate) fn detailed(
    image: &tiny_skia::Pixmap,
    english: bool,
    raw: &mut serde_json::Value,
) -> Result<String, String> {
    // SAFETY: 调用者创建了全新的工作线程，所有 WinRT 对象在退出前释放。
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
    let result = if !english
        && !crate::settings::recognition::Recognition::load().windows_only
        && let Some(text) = super::paddle::detailed(image, raw)
    {
        Ok(text)
    } else {
        read(image.clone(), english, raw)
    };
    unsafe { RoUninitialize() };
    result
}

fn read(mut image: tiny_skia::Pixmap, english: bool, raw: &mut Value) -> Result<String, String> {
    let limit = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
    if image.width().max(image.height()) > limit {
        return Err(format!("{} {limit} px", L::MaxSide.t()));
    }
    let tag = if english { "en-US" } else { "zh-Hans-CN" };
    let engine = Language::CreateLanguage(&HSTRING::from(tag))
        .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
        .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
        .map_err(|_| L::MissingPack.t().to_owned())?;
    for px in image.data_mut().chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let result = CryptographicBuffer::CreateFromByteArray(image.data())
        .and_then(|buf| {
            SoftwareBitmap::CreateCopyFromBuffer(
                &buf,
                BitmapPixelFormat::Bgra8,
                image.width() as i32,
                image.height() as i32,
            )
        })
        .and_then(|bitmap| engine.RecognizeAsync(&bitmap)?.join())
        .and_then(|result| result.Lines())
        .map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    let mut blocks = Vec::new();
    for line in result {
        let text = line.Text().map_err(|e| e.to_string())?.to_string();
        if !text.trim().is_empty() {
            lines.push(compact(&text));
            if let Ok(words) = line.Words() {
                blocks.extend(word_blocks(words.into_iter().filter_map(|word| {
                    let t = word.Text().ok()?.to_string();
                    let b = word.BoundingRect().ok()?;
                    Some((t, b.X, b.Y, b.X + b.Width, b.Y + b.Height))
                })));
            }
        }
    }
    if lines.is_empty() {
        return Err(L::NoText.t().into());
    }
    *raw = Value::Array(blocks);
    Ok(lines.join("\r\n"))
}

type Word = (String, f32, f32, f32, f32);
/// Keep a phrase together, split table cells at large horizontal gaps.
fn word_blocks(words: impl Iterator<Item = Word>) -> Vec<Value> {
    let mut cells: Vec<Word> = vec![];
    for (text, x, y, r, b) in words {
        if let Some((phrase, _, top, right, bottom)) = cells.last_mut()
            && x - *right < (b - y).max(4.) * 0.85
        {
            phrase.push(' ');
            phrase.push_str(&text);
            *top = top.min(y);
            *right = right.max(r);
            *bottom = bottom.max(b);
        } else {
            cells.push((text, x, y, r, b));
        }
    }
    cells
        .into_iter()
        .map(|(text, x, y, r, b)| json!({"text":text,"box":[[x,y],[r,y],[r,b],[x,b]]}))
        .collect()
}
/// A single space inserted by the Windows Chinese recognizer between adjacent Han glyphs.
fn compact(text: &str) -> String {
    let han = |c: char| ('\u{3400}'..='\u{9fff}').contains(&c);
    let mut chars = text.chars().peekable();
    let mut prev = ' ';
    let mut out = String::with_capacity(text.len());
    while let Some(c) = chars.next() {
        if c == ' ' && han(prev) && chars.peek().copied().is_some_and(han) {
            continue;
        }
        out.push(c);
        prev = c;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_spacing_and_cells() {
        assert_eq!(super::compact("中 文 测 试 AirSnip OCR"), "中文测试 AirSnip OCR");
        let words = [
            ("New".into(), 2., 1., 24., 16.),
            ("York".into(), 28., 1., 60., 16.),
            ("48".into(), 150., 0., 172., 16.),
        ];
        let blocks = super::word_blocks(words.into_iter());
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["text"], "New York");
        assert_eq!(blocks[1]["text"], "48");
    }
    #[test]
    #[ignore = "Requires the local Windows OCR language pack and fixture"]
    fn windows_cells() {
        use super::*;
        let image =
            tiny_skia::Pixmap::load_png(format!("{}/table.png", std::env::var("AIRSNIP_OCR_SAMPLE").unwrap())).unwrap();
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.unwrap();
        let mut raw = Value::Null;
        let text = read(image, false, &mut raw).unwrap();
        unsafe { RoUninitialize() };
        assert!(text.contains("London"));
        assert!(raw.as_array().unwrap().len() >= 12, "{raw}");
    }
    #[test]
    #[ignore = "本机 Windows OCR 集成测试，需设置 AIRSNIP_OCR_SAMPLE"]
    fn sample() {
        let dir = std::env::var("AIRSNIP_OCR_SAMPLE").unwrap();
        for (file, english, expected) in [
            ("zh", false, "中文测试"),
            ("en", false, "Hello123"),
            ("en", true, "Hello123"),
        ] {
            let image = tiny_skia::Pixmap::load_png(format!("{dir}/{file}.png")).unwrap();
            let text = std::thread::spawn(move || super::recognize(image, english))
                .join()
                .unwrap()
                .unwrap();
            assert!(text.replace(' ', "").contains(expected), "{text}");
        }
    }
    #[test]
    #[ignore = "需要 Windows OCR 语言包"]
    fn blank_and_cancelled() {
        let mut image = tiny_skia::Pixmap::new(400, 100).unwrap();
        image.fill(tiny_skia::Color::WHITE);
        let (tx, rx) = std::sync::mpsc::channel();
        drop(rx);
        std::thread::spawn(move || {
            let result = super::recognize(image, false);
            assert_eq!(result.unwrap_err(), super::L::NoText.t());
            assert!(tx.send("late result").is_err());
        })
        .join()
        .unwrap();
    }
}

#[test]
#[ignore = "使用 AIRSNIP_BENCH 图片对比本机引擎"]
fn compare_engines() {
    let image = tiny_skia::Pixmap::load_png(std::env::var("AIRSNIP_BENCH").unwrap()).unwrap();
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.unwrap();
    println!("Windows: {:?}", read(image.clone(), false, &mut Value::Null));
    let start = std::time::Instant::now();
    let result = super::paddle::infer(&image).unwrap();
    println!("Paddle {:?}: {}", start.elapsed(), result);
    unsafe { RoUninitialize() };
    assert!(result.contains("Epic / Steam / GOG / Microsoft / Ubisoft") && result.contains("Cloudflare"));
    assert!(result.contains("https://github.com/hjtr7mymht-dot/free-games-claimer-cn"));
}
