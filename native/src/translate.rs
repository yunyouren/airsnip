// SPDX-License-Identifier: GPL-3.0-only
//! OCR-15. Local SentencePiece and bounded CPU translation. URLs stay literal.
use super::Result;
use sentencepiece_rs::SentencePieceProcessor;
use std::ffi::{CStr, CString, c_char, c_void};
type Handle = *mut c_void;
type Infer = unsafe extern "C" fn(Handle, *const *const c_char, usize, *mut c_char, usize) -> bool;
struct Translator {
    handle: Handle,
    infer: Infer,
    destroy: unsafe extern "C" fn(Handle),
    _module: libloading::Library,
    tokenizer: SentencePieceProcessor,
    zh: bool,
}
impl Drop for Translator {
    fn drop(&mut self) {
        // The owning library stays loaded through this call.
        unsafe { (self.destroy)(self.handle) }
    }
}
impl Translator {
    fn load(zh: bool) -> Result<Self> {
        let lang = if zh { "en_zh" } else { "zh_en" };
        let folder = format!("models/translate-{lang}-1_9");
        let tokenizer = SentencePieceProcessor::open(format!("{folder}/sentencepiece.model"))?;
        let path = CString::new(format!("{folder}/model"))?;
        let dll = std::env::current_exe()?.with_file_name("translate.dll");
        // Names and types match native/translate.cpp. No user-supplied DLL path.
        unsafe {
            let lib = libloading::Library::new(dll)?;
            let create = lib.get::<unsafe extern "C" fn(*const c_char) -> Handle>(b"create_translator")?;
            let infer = *lib.get::<Infer>(b"translate_tokens")?;
            let destroy = *lib.get::<unsafe extern "C" fn(Handle)>(b"free_translator")?;
            let handle = create(path.as_ptr());
            if handle.is_null() {
                return Err("model".into());
            }
            Ok(Self {
                handle,
                infer,
                destroy,
                _module: lib,
                tokenizer,
                zh,
            })
        }
    }
    fn sentence(&self, part: &str) -> Result<String> {
        if part.trim().is_empty() {
            return Ok(part.to_owned());
        }
        let pieces = self.tokenizer.encode(part)?;
        let mut words = pieces.as_slice();
        let mut result = String::new();
        while !words.is_empty() {
            let n = if words.len() > 200 {
                (81..=200)
                    .rev()
                    .find(|&i| ".!?。！？,，".contains(words[i - 1].as_str()))
                    .unwrap_or(200)
            } else {
                words.len()
            };
            let buf = words[..n]
                .iter()
                .map(|s| CString::new(s.as_bytes()))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let ptrs = buf.iter().map(|c| c.as_ptr()).collect::<Vec<_>>();
            let mut out = vec![0u8; 131072];
            // C++ borrows the pointers only for this call and checks the output capacity.
            if !unsafe { (self.infer)(self.handle, ptrs.as_ptr(), n, out.as_mut_ptr().cast(), out.len()) } {
                return Err("translation".into());
            }
            let rendered = CStr::from_bytes_until_nul(&out)?.to_str()?.replace('▁', " ");
            if !result.is_empty() {
                result.push(' ')
            }
            result.push_str(rendered.trim());
            words = &words[n..];
        }
        if self.zh {
            let mut clean = String::new();
            let han = |c: char| ('一'..='鿿').contains(&c);
            for c in result.chars() {
                if clean.ends_with(' ') && ("，。！？：；、）".contains(c) || han(c) && clean.trim_end().ends_with(han))
                {
                    clean.truncate(clean.trim_end().len())
                }
                clean.push(c)
            }
            result = clean;
        }
        if part.starts_with(char::is_whitespace) {
            result.insert(0, ' ')
        }
        if part.ends_with(char::is_whitespace) {
            result.push(' ')
        }
        Ok(result)
    }
}
pub fn run(text: &str, zh: bool) -> Result<String> {
    let engine = Translator::load(zh)?;
    let mut result = String::new();
    for (i, mut line) in text.split('\n').enumerate() {
        if i > 0 {
            result.push('\n')
        }
        while let Some(start) = ["http://", "https://"]
            .into_iter()
            .filter_map(|prefix| line.find(prefix))
            .min()
        {
            result.push_str(&engine.sentence(&line[..start])?);
            line = &line[start..];
            let end = line
                .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(line.len());
            result.push_str(&line[..end]);
            line = &line[end..];
        }
        result.push_str(&engine.sentence(line)?);
    }
    Ok(result)
}
