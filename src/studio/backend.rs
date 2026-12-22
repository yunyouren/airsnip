// SPDX-License-Identifier: GPL-3.0-only
//! Local data-only processing via anonymous pipes. No file or command-line capture data.
use super::{L, Photo, Recognition};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::Duration,
};
use tiny_skia::Pixmap;
mod cells;
mod pictures;
mod records;

#[derive(Clone, Default)]
pub(super) struct TextResult {
    pub text: String,
    pub smart: String,
    pub raw: String,
    pub blocks: Value,
}
pub(super) fn ocr(image: &Pixmap, opts: &Recognition) -> Result<TextResult, String> {
    let mut blocks = Value::Null;
    let smart = crate::overlay::ocr::detailed(image, false, &mut blocks)?.replace("\r\n", "\n");
    let raw = crate::overlay::ocr::original(&blocks).unwrap_or_else(|| smart.clone());
    let text = if opts.smart { smart.clone() } else { raw.clone() };
    Ok(TextResult {
        text,
        smart,
        raw,
        blocks,
    })
}

pub(super) struct Response {
    pub meta: Value,
    pub blob: Vec<u8>,
}
impl Response {
    pub fn picture(&self) -> Option<Photo> {
        Pixmap::decode_png(&self.blob).ok().map(std::sync::Arc::new)
    }
    pub fn text(&self) -> String {
        self.meta["text"].as_str().unwrap_or_default().to_owned()
    }
}
fn fail(e: impl std::fmt::Display) -> String {
    format!("{}  ·  {e}", L::Failed.t())
}

pub(super) fn request(mut meta: Value, photos: &[Photo]) -> Result<Response, String> {
    match meta["op"].as_str().unwrap_or_default() {
        "table" => return cells::table(meta["blocks"].take()),
        "xlsx" => return cells::xlsx(meta["rows"].take()),
        "compose" => return pictures::compose(&meta, photos),
        "qr" => return pictures::codes(photos.first().ok_or_else(|| L::NoCode.t().to_owned())?),
        "add" | "edit" | "get" | "list" | "star" | "remove" | "clear" => {
            return records::run(
                &crate::settings::Config::config_dir().join("history.sqlite3"),
                &meta,
                photos,
            );
        }
        "preview" | "formula" | "translate" => {}
        _ => return Err(L::ActionError.t().into()),
    }
    let root = std::env::current_exe()
        .map_err(fail)?
        .parent()
        .ok_or_else(|| L::ActionError.t().to_string())?
        .to_owned();
    #[cfg(test)]
    let root = std::env::var_os("AIRSNIP_TEST_RUNTIME")
        .map(std::path::PathBuf::from)
        .unwrap_or(root);
    let data = photos
        .iter()
        .map(|p| p.encode_png().map_err(fail))
        .collect::<Result<Vec<_>, _>>()?;
    meta["lengths"] = json!(data.iter().map(Vec::len).collect::<Vec<_>>());
    let mut child = Command::new(root.join("airsnip-engine.exe"))
        .current_dir(&root)
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(fail)?;
    let _job = crate::app::child::lifetime(&child).ok();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let pump = std::thread::spawn(move || {
        let result = (|| -> std::io::Result<Vec<u8>> {
            writeln!(input, "{meta}")?;
            for bytes in data {
                input.write_all(&bytes)?;
            }
            drop(input);
            let mut buf = Vec::new();
            output.read_to_end(&mut buf)?;
            Ok(buf)
        })();
        let _ = tx.send(result);
    });
    let result = rx.recv_timeout(Duration::from_secs(55));
    if !matches!(result, Ok(Ok(_))) {
        let _ = child.kill();
    }
    let _ = child.wait();
    let _ = pump.join();
    let mut bytes = result.map_err(fail)?.map_err(fail)?;
    let split = bytes
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| L::ActionError.t().to_owned())?;
    let meta: Value = serde_json::from_slice(&bytes[..split]).map_err(fail)?;
    if let Some(err) = meta["error"].as_str() {
        if err == "dimensions" {
            return Err(L::Large.t().to_owned());
        }
        return Err(fail(err));
    }
    bytes.drain(..=split);
    Ok(Response { meta, blob: bytes })
}

pub(super) fn db(action: &str, id: i64, text: &str, photos: &[Photo], opts: &Recognition) -> Result<Response, String> {
    request(
        json!({"op":action,"id":id,"text":text,"limit":opts.limit,"days":opts.days}),
        photos,
    )
}
pub(super) fn record(image: Photo, text: String, opts: &Recognition) {
    let opts = opts.clone();
    std::thread::spawn(move || {
        if let Err(e) = db("add", 0, &text, &[image], &opts) {
            use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};
            crate::app::message_box(crate::app::main_window(), &e, MB_OK | MB_ICONWARNING);
        }
    });
}

#[cfg(test)]
mod tests;
