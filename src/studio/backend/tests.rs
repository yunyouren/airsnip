// SPDX-License-Identifier: GPL-3.0-only
//! Native worker regression tests. No desktop, clipboard or real user history.
use super::*;
fn sample() -> Photo {
    let mut p = Pixmap::new(300, 150).unwrap();
    p.fill(tiny_skia::Color::WHITE);
    for y in 25..125 {
        for x in 25..125 {
            let i = (y * 300 + x) * 4;
            p.data_mut()[i..i + 3].fill(30);
        }
    }
    std::sync::Arc::new(p)
}
#[test]
fn montage_and_trim() {
    let a = sample();
    let mut m = json!({"op":"compose","bg":"#ffffff","trim":true});
    let pic = request(m.clone(), std::slice::from_ref(&a)).unwrap().picture().unwrap();
    assert_eq!((pic.width(), pic.height()), (100, 100));
    m = json!({"op":"compose","width":150,"cols":2,"margin":15,"gap":10,"radius":10,"labels":true,"shadow":true});
    let pic = request(m, &[a.clone(), a]).unwrap().picture().unwrap();
    assert_eq!((pic.width(), pic.height()), (340, 141));
    assert!(pic.pixel(55, 55).unwrap().red() < 60);
}
#[test]
fn records_roundtrip() {
    let path = std::env::temp_dir().join(format!(
        "airsnip-test-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(!path.exists());
    let op = |action: &str, id: i64| {
        records::run(
            &path,
            &json!({"op":action,"text":action,"id":id,"limit":1,"days":30}),
            &[sample()],
        )
        .unwrap()
    };
    assert_eq!(op("list", 0).meta["entries"], json!([]));
    assert!(!path.exists());
    let key = op("add", 0).meta["id"].as_i64().unwrap();
    op("star", key);
    op("edit", key);
    op("add", 0);
    op("add", 0);
    assert_eq!(op("list", 0).meta["entries"].as_array().unwrap().len(), 2);
    let entry = op("get", key);
    assert_eq!(entry.text(), "edit");
    assert_eq!(entry.picture().unwrap().data(), sample().data());
    op("remove", key);
    assert_eq!(op("clear", 0).meta["entries"], json!([]));
    std::fs::remove_file(path).unwrap();
}
#[test]
fn table_and_excel() {
    let block = |x: i32, y: i32, v: &str| json!({"text":v,"box":[[x,y],[x+35,y],[x+35,y+12],[x,y+12]]});
    let r = request(
        json!({"op":"table","blocks":[block(100,20,"0123"),block(0,0,"城市"),block(100,0,"编号"),block(0,20,"=2+2")]}),
        &[],
    )
    .unwrap();
    assert_eq!(r.meta["rows"], json!([["城市", "编号"], ["=2+2", "0123"]]));
    let file = request(json!({"op":"xlsx","rows":r.meta["rows"]}), &[]).unwrap();
    assert!(file.blob.starts_with(b"PK"));
    if let Some(dir) = std::env::var_os("AIRSNIP_NATIVE_FIXTURES") {
        std::fs::write(std::path::PathBuf::from(dir).join("native.xlsx"), file.blob).unwrap();
    }
}
#[test]
#[ignore = "offline sample prepared by studio/check.py"]
fn decode_fixture() {
    let path = std::path::PathBuf::from(std::env::var_os("AIRSNIP_NATIVE_FIXTURES").unwrap());
    let im = Pixmap::load_png(path.join("qr.png")).unwrap();
    assert_eq!(
        request(json!({"op":"qr"}), &[im.into()]).unwrap().text(),
        "https://example.org/airsnip"
    );
}

#[test]
#[ignore = "Requires the standalone worker, models and offline fixtures"]
fn native_pipeline() {
    let path = std::path::PathBuf::from(std::env::var_os("AIRSNIP_NATIVE_FIXTURES").unwrap());
    let pic = |file: &str| Pixmap::load_png(path.join(file)).unwrap();
    let task = |m: Value, p: &[Photo]| request(m, p).unwrap();
    let tex = task(json!({"op":"formula"}), &[pic("formula.png").into()]);
    assert!(tex.text().contains(r"\frac") && tex.picture().is_some());
    assert!(task(json!({"op":"preview","text":tex.text()}), &[]).picture().is_some());
    for (zh, s, expected) in [
        (true, "The file has been saved.", "保存"),
        (false, "图片已经保存在本地。", "saved"),
    ] {
        let input = format!("{s}\nhttps://example.org/ocr-test");
        let output = task(json!({"op":"translate","to_zh":zh,"text":input}), &[]).text();
        assert!(output.contains(expected) && output.ends_with("https://example.org/ocr-test"));
    }
    let table = ocr(&pic("table.png"), &Recognition::default()).unwrap();
    let cells = task(json!({"op":"table","blocks":table.blocks}), &[]);
    assert_eq!(
        cells.meta["rows"],
        json!([
            ["City", "Sales", "Orders"],
            ["London", "640", "32"],
            ["Paris", "518", "23"],
            ["Tokyo", "770", "35"]
        ])
    );
    crate::overlay::shutdown_ocr();
}
