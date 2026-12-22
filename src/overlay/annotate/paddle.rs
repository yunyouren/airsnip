// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. Local PP-OCRv4 worker. Reuse until the configured idle deadline.
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(serde::Deserialize)]
struct Block {
    text: String,
    #[serde(rename = "box")]
    corners: [[f64; 2]; 4],
}

#[cfg(test)]
pub(super) fn infer(image: &tiny_skia::Pixmap) -> Option<String> {
    detailed(image, &mut serde_json::Value::Null)
}
pub(super) fn detailed(image: &tiny_skia::Pixmap, raw: &mut serde_json::Value) -> Option<String> {
    let exe = std::env::current_exe().ok()?.with_file_name("airsnip-engine.exe");
    #[cfg(test)]
    let exe = std::env::var_os("AIRSNIP_TEST_RUNTIME")
        .map(|dir| std::path::PathBuf::from(dir).join("airsnip-engine.exe"))
        .unwrap_or(exe);
    if !exe.is_file() {
        return None;
    }
    let png = image.encode_png().ok()?;
    let idle = Duration::from_secs(crate::settings::recognition::Recognition::load().idle);
    let mut slot = ENGINE.lock().ok()?;
    if slot
        .as_mut()
        .is_some_and(|e| e.timeout != idle || e.idle.elapsed() >= idle || !matches!(e.child.try_wait(), Ok(None)))
    {
        slot.take();
    }
    if slot.is_none() {
        let engine = Engine::start(&exe, idle)?;
        let pid = engine.child.id();
        *slot = Some(engine);
        // 每个实例一个定时线程。连续请求只推进截止时间，无需轮询。
        std::thread::spawn(move || {
            let mut remaining = idle;
            loop {
                std::thread::sleep(remaining);
                let Ok(mut slot) = ENGINE.lock() else { return };
                let Some(e) = slot.as_ref() else { return };
                if e.child.id() != pid {
                    return;
                }
                remaining = idle.saturating_sub(e.idle.elapsed());
                if remaining.is_zero() {
                    slot.take();
                    return;
                }
            }
        });
    }
    let engine = slot.as_mut()?;
    let reply = engine.request(png);
    engine.idle = Instant::now();
    let Some(mut json) = reply else {
        slot.take();
        return None;
    };
    drop(slot);
    if json["code"] != 100 {
        return None;
    }
    *raw = json["data"].take();
    let blocks = serde_json::from_value(raw.clone()).ok()?;
    assemble(blocks)
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

pub(crate) fn shutdown() {
    if let Ok(mut slot) = ENGINE.lock() {
        slot.take();
    }
}

struct Engine {
    child: std::process::Child,
    _job: std::os::windows::io::OwnedHandle,
    timeout: Duration,
    requests: mpsc::Sender<Vec<u8>>,
    replies: mpsc::Receiver<String>,
    idle: Instant,
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Engine {
    fn start(exe: &std::path::Path, timeout: Duration) -> Option<Self> {
        let mut child = Command::new(exe)
            .arg("--ocr")
            .current_dir(exe.parent()?)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let Ok(job) = crate::app::child::lifetime(&child) else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        let mut input = child.stdin.take()?;
        let mut lines = BufReader::new(child.stdout.take()?).lines();
        let (requests, rx) = mpsc::channel::<Vec<u8>>();
        let (tx, replies) = mpsc::channel();
        std::thread::spawn(move || -> Option<()> {
            while !lines.next()?.ok()?.contains("OCR init completed.") {}
            for encoded in rx {
                input
                    .write_all(&u32::try_from(encoded.len()).ok()?.to_le_bytes())
                    .ok()?;
                input.write_all(&encoded).ok()?;
                drop(encoded);
                tx.send(lines.next()?.ok()?).ok()?;
            }
            Some(())
        });
        Some(Self {
            child,
            _job: job,
            timeout,
            requests,
            replies,
            idle: Instant::now(),
        })
    }

    fn request(&self, encoded: Vec<u8>) -> Option<serde_json::Value> {
        self.requests.send(encoded).ok()?;
        let reply = self.replies.recv_timeout(Duration::from_secs(10)).ok()?;
        serde_json::from_str(&reply).ok()
    }
}

#[test]
#[ignore = "真实计时，使用 AIRSNIP_BENCH 图片，单独运行"]
fn idle_release() {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.unwrap();
    let img = tiny_skia::Pixmap::load_png(std::env::var("AIRSNIP_BENCH").unwrap()).unwrap();
    let run = || {
        let start = Instant::now();
        let text = infer(&img).unwrap();
        let pid = ENGINE.lock().unwrap().as_ref().unwrap().child.id();
        println!("pid {pid} elapsed {:?}", start.elapsed());
        (pid, text)
    };
    let first = run();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(first, run());
    std::thread::sleep(Duration::from_secs(58));
    assert!(ENGINE.lock().unwrap().is_some());
    std::thread::sleep(Duration::from_secs(3));
    assert!(ENGINE.lock().unwrap().is_none());
    assert_eq!(first.1, run().1);
    shutdown();
    unsafe { RoUninitialize() };
}

fn url(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}
fn han(c: char) -> bool {
    ('一'..='鿿').contains(&c)
}

type Line = (String, f64, f64, f64, f64);
/// Keep fragments on the same visual line together in either layout mode.
fn visual_lines(blocks: Vec<Block>) -> Vec<Line> {
    let mut rows: Vec<Line> = Vec::new();
    for b in blocks {
        let text = b.text.trim();
        if text.is_empty() {
            continue;
        }
        let [[x, y], _, [right, bottom], _] = b.corners;
        let h = (bottom - y).max(1.);
        if let Some((s, _, top, end, height)) = rows.last_mut()
            && (y - *top).abs() < h.min(*height) * 0.45
            && x >= *end - h * 0.55
        {
            if !url(s) {
                s.push(' ');
            }
            s.push_str(text);
            *end = right;
        } else {
            rows.push((text.into(), x, y, right, h));
        }
    }
    rows
}
pub(crate) fn original(raw: &serde_json::Value) -> Option<String> {
    let blocks = serde_json::from_value(raw.clone()).ok()?;
    let lines = visual_lines(blocks);
    (!lines.is_empty()).then(|| lines.into_iter().map(|l| l.0).collect::<Vec<_>>().join("\n"))
}

fn assemble(blocks: Vec<Block>) -> Option<String> {
    let rows = visual_lines(blocks);
    let width = rows.iter().map(|r| r.3 - r.1).fold(0., f64::max);
    let mut out = String::new();
    for (i, (s, x, y, _, h)) in rows.iter().enumerate() {
        if i > 0 {
            let (prev, left, top, end, height) = &rows[i - 1];
            let aligned = (left - x).abs() < *h && y - top < height.max(*h) * 2.1;
            if aligned
                && url(prev)
                && prev.ends_with(['-', '/', '_', '?', '=', '&'])
                && !url(s)
                && s.is_ascii()
                && !s.contains(char::is_whitespace)
            {
                // 保留链接末尾的连字符。
            } else if aligned
                && !url(s)
                && !url(prev)
                && end - left > width * 0.75
                && (prev.chars().any(han) || s.chars().any(han))
                && !prev.ends_with(['。', '！', '？', '；'])
            {
                if !prev.ends_with(han) || !s.starts_with(han) {
                    out.push(' ');
                }
            } else {
                out.push_str("\r\n");
            }
        }
        if url(s) {
            out.push_str(s);
            continue;
        }
        // 中文段落里的项目分隔符，不改网址、路径或纯英文标识符。
        let list = s.chars().any(han)
            && (s.matches('/').count() >= 2 || (i > 0 && rows[i - 1].0.ends_with('/')))
            && !s.contains("://")
            && !s.starts_with('/');
        let mut last = ' ';
        for c in s.chars() {
            if (list && ((c == '/' && last.is_ascii_alphabetic()) || (last == '/' && c.is_ascii_alphabetic())))
                || (last == '+' && han(c) && s.starts_with('+'))
                || (han(last) && c.is_ascii_alphanumeric())
                || (last.is_ascii_alphanumeric() && han(c))
            {
                out.push(' ');
            }
            out.push(c);
            last = c;
        }
    }
    (!out.is_empty()).then_some(out)
}
