// SPDX-License-Identifier: GPL-3.0-only
//! OCR-16. Only the explicit manual paste action touches the clipboard.
mod site;
use super::*;
use rand_core::{OsRng, RngCore};
use site::Mode;
pub(crate) use site::Site;
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

const TARGET: &str = "https://www.bing.com/images/detail/search?iss=sbiupload&FORM=ANCMS1#enterInsights";
impl Card {
    pub fn visual_search(&mut self) {
        if self.tool != Some(Tool::Visual) {
            return;
        }
        let Some(pic) = self.images.current() else { return };
        let site = if self.visual.custom {
            self.visual.clone()
        } else {
            Site::bing()
        };
        if !site.valid() {
            self.notify(L::BadSite.t());
            return;
        }
        let ask = if site.paste() {
            L::AskPaste
        } else if site.custom {
            L::AskUpload
        } else {
            L::VisualConfirm
        };
        if !confirm(self.hwnd, &format!("{}\n\n{}", ask.t(), site.url)) {
            return;
        }
        if site.paste() {
            if crate::output::copy_to_clipboard(&pic).is_err() {
                self.notify(L::ClipboardFail.t());
                return;
            }
            app::open::url(&site.url);
            self.notify(L::PasteHint.t());
            return;
        }
        self.launch(tasks::Job::Visual, move || {
            let bytes = thumbnail(&pic).ok_or_else(|| L::VisualFail.t().to_owned())?;
            deliver(&site, &bytes, app::open::url).map_err(|_| L::VisualFail.t().to_owned())?;
            Ok(backend::Response {
                meta: serde_json::Value::Null,
                blob: vec![],
            })
        });
    }
}

fn thumbnail(pic: &Pixmap) -> Option<Vec<u8>> {
    let (w, h) = (pic.width(), pic.height());
    let ratio = (1280. / w.max(h) as f32).min(1.);
    let size = |x: u32| (x as f32 * ratio).round().max(1.) as u32;
    let mut reduced = Pixmap::new(size(w), size(h))?;
    reduced.fill(tiny_skia::Color::WHITE);
    reduced.draw_pixmap(
        0,
        0,
        pic.as_ref(),
        &tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        tiny_skia::Transform::from_scale(size(w) as f32 / w as f32, size(h) as f32 / h as f32),
        None,
    );
    let mut jpeg = vec![];
    jpeg_encoder::Encoder::new(&mut jpeg, 90)
        .encode(
            reduced.data(),
            size(w) as u16,
            size(h) as u16,
            jpeg_encoder::ColorType::Rgba,
        )
        .ok()?;
    Some(jpeg)
}

fn deliver(site: &Site, bytes: &[u8], launch: impl FnOnce(&str)) -> io::Result<()> {
    if !site.valid() || site.mode == Mode::Paste {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut random = [0u8; 24];
    OsRng
        .try_fill_bytes(&mut random)
        .map_err(|_| io::Error::other("random"))?;
    let token = random.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let host = listener.local_addr()?.to_string();
    launch(&format!("http://{host}/{token}"));
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut socket, _)) => {
                socket.set_read_timeout(Some(Duration::from_millis(750)))?;
                socket.set_write_timeout(Some(Duration::from_secs(4)))?;
                if authorized(&mut socket, &host, &token).unwrap_or(false) {
                    drop(listener);
                    return respond(&mut socket, bytes, &token, site);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(35)),
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}
fn authorized(stream: &mut TcpStream, host: &str, token: &str) -> io::Result<bool> {
    let mut header = [0; 16384];
    let mut n = 0;
    let start = Instant::now();
    while n < header.len() && start.elapsed() < Duration::from_secs(2) {
        let len = stream.read(&mut header[n..])?;
        if len == 0 {
            return Ok(false);
        }
        n += len;
        if header[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            let Ok(text) = std::str::from_utf8(&header[..n]) else {
                return Ok(false);
            };
            let mut lines = text.lines();
            return Ok(lines.next() == Some(format!("GET /{token} HTTP/1.1").as_str())
                && lines.any(|s| s.eq_ignore_ascii_case(&format!("Host: {host}"))));
        }
    }
    Ok(false)
}
fn respond(stream: &mut TcpStream, bytes: &[u8], nonce: &str, site: &Site) -> io::Result<()> {
    use windows::Security::Cryptography::CryptographicBuffer as Buffer;
    let data = Buffer::CreateFromByteArray(bytes)
        .and_then(|b| Buffer::EncodeToBase64String(&b))
        .map_err(|_| io::Error::other("encode"))?
        .to_string();
    let target = site.url.replace('&', "&amp;");
    let field = &site.field;
    let init = if site.mode == Mode::File {
        format!(
            r#"const dt=new DataTransfer();dt.items.add(new File([Uint8Array.from(atob("{data}"),c=>c.charCodeAt(0))],"image.jpg",{{type:"image/jpeg"}}));input.type="file";input.files=dt.files;"#
        )
    } else {
        format!(r#"input.value="{data}";"#)
    };
    let page = format!(
        r#"<!doctype html><meta charset="utf-8"><title>AirSnip</title>
<form action="{target}" method="post" enctype="multipart/form-data">
<input type="hidden" name="{field}"></form>
<script nonce="{nonce}">const form=document.querySelector("form"),input=document.querySelector("input");{init}HTMLFormElement.prototype.submit.call(form)</script>"#
    );
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}'; frame-ancestors 'none'; base-uri 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{page}",
        page.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_search_modes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        let mut site = Site::bing();
        site.custom = true;
        site.url = "https://search.example/upload?a=1&b=2".into();
        site.field = "query_image".into();
        site.mode = Mode::File;
        assert!(site.valid());
        respond(&mut server, b"fixture", "test", &site).unwrap();
        drop(server);
        let mut page = String::new();
        client.read_to_string(&mut page).unwrap();
        assert!(
            page.contains("query_image")
                && page.contains("new File(")
                && page.contains("a=1&amp;b=2")
                && !page.contains("www.bing.com")
        );
        site.mode = Mode::Paste;
        assert!(deliver(&site, b"fixture", |_| panic!("no upload")).is_err());
        let restored: Site = serde_json::from_str(&serde_json::to_string(&site).unwrap()).unwrap();
        assert!(restored.paste());
        assert_eq!(restored.url, site.url);
    }
    #[test]
    fn browser_handoff_is_single_use() {
        let pic = Pixmap::new(1600, 400).unwrap();
        let bytes = thumbnail(&pic).unwrap();
        let mut decoder = jpeg_decoder::Decoder::new(&bytes[..]);
        decoder.read_info().unwrap();
        let info = decoder.info().unwrap();
        assert_eq!((info.width, info.height), (1280, 320));
        let mut reader = None;
        deliver(&Site::bing(), &bytes, |url| {
            let path = url.strip_prefix("http://").unwrap().to_owned();
            reader = Some(std::thread::spawn(move || {
                let (host, key) = path.split_once('/').unwrap();
                let fetch = |k: &str| {
                    let mut s = TcpStream::connect(host).unwrap();
                    write!(s, "GET /{k} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
                    let mut page = String::new();
                    s.read_to_string(&mut page).unwrap();
                    page
                };
                assert!(fetch("wrong").is_empty());
                let page = fetch(key);
                assert!(
                    page.contains(&TARGET.replace('&', "&amp;")) && page.contains("imageBin") && page.contains("/9j/")
                );
                assert!(page.contains("no-store") && page.contains("no-referrer"));
                assert!(TcpStream::connect(host).is_err());
            }));
        })
        .unwrap();
        reader.unwrap().join().unwrap();
    }
}
