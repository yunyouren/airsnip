// SPDX-License-Identifier: GPL-3.0-only
//! Lazy single-file runtime. Only fixed, verified payloads enter the model cache.
mod ui;
use crate::i18n::studio::L;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

static LOCK: Mutex<()> = Mutex::new(());
const ENGINE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/engine.bin"));
const MANIFEST: &str = include_str!("../../packaging/models.json");
type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Copy, PartialEq)]
enum Pack {
    Ocr,
    Formula,
    Translation,
    Runtime,
}
use Pack::*;
const PACKS: [Pack; 3] = [Ocr, Formula, Translation];
impl Pack {
    fn name(self) -> &'static str {
        match self {
            Ocr => "PaddleOCR",
            Formula => L::Formula.t(),
            Translation => L::Translate.t(),
            Runtime => "ONNX Runtime",
        }
    }
    fn files(self) -> Vec<(&'static str, String, String)> {
        let mut items = vec![];
        let mut add = |src, inside: String, out: String| items.push((src, inside, out));
        match self {
            Runtime => {
                for f in ["onnxruntime.dll", "onnxruntime_providers_shared.dll"] {
                    add("runtime.zip", format!("onnxruntime/capi/{f}"), f.into())
                }
            }
            Ocr => {
                for f in ["ch_PP-OCRv4_det_infer.onnx", "ch_PP-OCRv4_rec_infer.onnx"] {
                    add(
                        "ocr.zip",
                        format!("rapidocr_onnxruntime/models/{f}"),
                        format!("models/ocr/{f}"),
                    )
                }
                add("keys", String::new(), "models/ocr/keys.txt".into());
            }
            Formula => {
                for f in ["decoder.onnx", "encoder.onnx", "image_resizer.onnx", "tokenizer.json"] {
                    add(f, String::new(), format!("models/formula/{f}"))
                }
            }
            Translation => {
                for (src, lang) in [("en_zh.zip", "en_zh"), ("zh_en.zip", "zh_en")] {
                    for file in [
                        "sentencepiece.model",
                        "model/config.json",
                        "model/model.bin",
                        "model/shared_vocabulary.json",
                    ] {
                        let path = format!("translate-{lang}-1_9/{file}");
                        add(src, path.clone(), format!("models/{path}"));
                    }
                }
                for f in ["ctranslate2.dll", "libiomp5md.dll", "cudnn64_9.dll"] {
                    add("ct-runtime.zip", format!("ctranslate2/{f}"), f.into())
                }
                add("translate.dll", String::new(), "translate.dll".into());
            }
        }
        items
    }
    fn ready(self, root: &Path) -> bool {
        self.files()
            .iter()
            .all(|(_, _, p)| root.join(p).metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
            && (!matches!(self, Ocr | Formula) || Runtime.ready(root))
    }
    fn remove(self, root: &Path) -> Result<()> {
        if self == Ocr {
            crate::overlay::shutdown_ocr();
        }
        for (_, _, file) in self.files() {
            let path = root.join(file);
            if path.is_file() {
                fs::remove_file(path).map_err(err)?;
            }
        }
        Ok(())
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn root() -> Result<PathBuf> {
    let app = std::env::current_exe().map_err(err)?;
    let dir = app.parent().ok_or_else(|| L::ActionError.t().to_owned())?;
    if ENGINE.is_empty() || (dir.join("airsnip-engine.exe").is_file() && dir.join("Models.cmd").is_file()) {
        return Ok(dir.into());
    }
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(|| L::ActionError.t().to_owned())?)
            .join("AirSnip-OCR"),
    )
}
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let result = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.map_err(err)
}
fn engine(root: &Path) -> Result<()> {
    static READY: OnceLock<()> = OnceLock::new();
    let path = root.join("airsnip-engine.exe");
    if !ENGINE.is_empty() && (READY.get().is_none() || !path.is_file()) {
        if fs::read(&path).ok().as_deref() != Some(ENGINE) {
            write(&path, ENGINE)?;
        }
        let _ = READY.set(());
    }
    Ok(())
}
pub(crate) fn runtime(op: &str) -> Result<PathBuf> {
    let root = root()?;
    if cfg!(test) {
        return Ok(root);
    }
    let _guard = LOCK.try_lock().map_err(err)?;
    engine(&root)?;
    let pack = match op {
        "ocr" => Ocr,
        "translate" => Translation,
        "formula" => Formula,
        _ => return Ok(root),
    };
    if !pack.ready(&root) && !ui::install(pack, &root, false) {
        return Err(L::MissingModel.t().into());
    }
    Ok(root)
}
pub(crate) fn manage() {
    if let Ok(_guard) = LOCK.try_lock()
        && let Ok(root) = root()
    {
        ui::manager(&root)
    }
}
fn fetch(pack: Pack, root: &Path, progress: &ui::Progress, force: bool) -> Result<()> {
    let manifest: serde_json::Value = serde_json::from_str(MANIFEST).map_err(err)?;
    if matches!(pack, Ocr | Formula) && (force || !Runtime.ready(root)) {
        if force {
            crate::overlay::shutdown_ocr();
        }
        fetch(Runtime, root, progress, force)?;
    }
    let mut last = "";
    let mut data = Vec::new();
    for (src, entry, path) in pack.files() {
        let dest = root.join(path);
        if !force && dest.metadata().is_ok_and(|m| m.len() > 0) {
            continue;
        }
        if src == "keys" {
            write(&dest, include_bytes!("../../packaging/keys.txt"))?;
            continue;
        }
        if src != last {
            data.clear();
            let url = manifest[src]["url"].as_str().ok_or_else(|| src.to_owned())?;
            crate::update::http::get(url, |chunk, n, total| {
                if n > 128 * 1024 * 1024 {
                    return Err(src.into());
                }
                progress.update(src, n, total)?;
                data.extend_from_slice(chunk);
                Ok(())
            })?;
            if format!("{:X}", Sha256::digest(&data)) != manifest[src]["sha256"] {
                return Err(format!("SHA-256: {src}"));
            }
            last = src;
        }
        if entry.is_empty() {
            write(&dest, &data)?
        } else {
            let mut zip = zip::ZipArchive::new(Cursor::new(&data)).map_err(err)?;
            let mut file = zip.by_name(&entry).map_err(err)?;
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).map_err(err)?;
            write(&dest, &buf)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Downloads public model files into a new test folder"]
    fn download_models() {
        let root = PathBuf::from(std::env::var_os("AIRSNIP_NEW_CACHE").unwrap());
        fs::create_dir(&root).unwrap();
        assert!(!ENGINE.is_empty());
        engine(&root).unwrap();
        let progress = ui::Progress::silent();
        for pack in PACKS {
            println!("{}", pack.name());
            fetch(pack, &root, &progress, false).unwrap();
            assert!(pack.ready(&root));
            fetch(pack, &root, &progress, false).unwrap();
        }
    }
    #[test]
    fn remove_only_selected_files() {
        let root = std::env::temp_dir().join(format!("airsnip-pack-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for p in [Runtime, Formula, Ocr] {
            for (_, _, file) in p.files() {
                write(&root.join(file), b"fixture").unwrap()
            }
            assert!(p.ready(&root));
        }
        Formula.remove(&root).unwrap();
        assert!(!Formula.ready(&root));
        assert!(Ocr.ready(&root));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn payloads_are_pinned() {
        let index: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
        for p in [Runtime, Ocr, Formula, Translation] {
            for (src, _, dest) in p.files() {
                assert!(
                    Path::new(&dest)
                        .components()
                        .all(|p| matches!(p, std::path::Component::Normal(_)))
                );
                if src != "keys" {
                    assert!(index[src]["url"].as_str().unwrap().starts_with("https://"));
                    assert_eq!(index[src]["sha256"].as_str().unwrap().len(), 64)
                }
            }
        }
    }
}
