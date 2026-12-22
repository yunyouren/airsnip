# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the worker over real pipes in a disposable application profile."""
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image, ImageDraw, ImageFont
import zxingcpp as z
from openpyxl import load_workbook


def png(image):
    data = io.BytesIO()
    image.save(data, format="PNG")
    return data.getvalue()


def request(op, images=(), **kwargs):
    req = dict(op=op, lengths=list(map(len, images)), days=30, limit=30)
    req.update(kwargs)
    payload = json.dumps(req).encode() + b"\n" + b"".join(images)
    cmd = [sys.executable, "-E", "-s", "-X", "utf8", str(Path(__file__).with_name("worker.py"))]
    data = subprocess.check_output(cmd, input=payload, timeout=60)
    header, blob = data.split(b"\n", 1)
    meta = json.loads(header)
    assert "error" not in meta, (op, meta)
    return meta, blob


def fixture(name, data):
    if os.getenv("AIRSNIP_TOOL_DUMP"):
        (Path(os.environ["AIRSNIP_TOOL_DUMP"]) / name).write_bytes(data)


def verify():
    image = Image.new("RGB", (300, 150), "white")
    ImageDraw.Draw(image).rectangle((25, 25, 124, 124), fill="#c66151")
    blob = png(image)
    opts = dict(cols=2, width=150, margin=15, gap=10, labels=True,
                bg="#ffffff", radius=10, shadow=True, trim=False)
    _, montage = request("compose", [blob, blob], **opts)
    assert Image.open(io.BytesIO(montage)).size == (340, 141)
    opts.update(width=0, trim=True, margin=0, labels=False)
    _, crop = request("compose", [blob], **opts)
    assert Image.open(io.BytesIO(crop)).size == (100, 100)
    code = z.create_barcode("https://example.org/airsnip", z.BarcodeFormat.QRCode)
    qr = png(Image.fromarray(np.asarray(z.write_barcode_to_image(code, scale=6))))
    assert request("qr", [qr])[0]["text"] == "https://example.org/airsnip"
    fixture("qr.png", qr)
    rows = [["City", "Sales", "Orders"], ["London", "640", "32"], ["Paris", "518", "23"], ["Tokyo", "770", "35"]]
    table = Image.new("RGB", (650, 284), "white")
    draw = ImageDraw.Draw(table)
    font = ImageFont.truetype("arial.ttf", 34)
    data = []
    for i, line in enumerate(rows):
        for j, cell in enumerate(line):
            x, y = 24 + 212*j, 15 + 68*i
            draw.text((x, y), cell, font=font, fill="#202020")
            data.append({"text": cell, "box": [[x, y], [x+80, y], [x+80, y+30], [x, y+30]]})
    fixture("table.png", png(table))
    assert request("table", blocks=data)[0]["rows"] == rows
    xlsx = request("xlsx", rows=rows + [["=2+2", "0123"]])[1]
    book = load_workbook(io.BytesIO(xlsx))
    assert book.active["A5"].data_type == "s" and book.active["B5"].value == "0123"
    print("compose, crop, QR, table, XLSX ok", flush=True)
    assert request("list")[0]["entries"] == []
    assert not (Path(os.environ["APPDATA"]) / "airsnip-ocr/history.sqlite3").exists()
    key = request("add", [blob], text="Example")[0]["id"]
    request("star", id=key)
    for text in ("Second", "Third"):
        request("add", [blob], text=text, limit=1)
    entries = request("list")[0]["entries"]
    assert len(entries) == 2 and entries[0][3]
    request("edit", id=key, text="Updated")
    assert request("get", id=key) == ({"text": "Updated"}, blob)
    request("remove", id=entries[1][0])
    assert len(request("list")[0]["entries"]) == 1
    assert request("clear")[0]["entries"] == []
    print("local archive CRUD, favorites and retention ok", flush=True)
    for to_zh, source in [(True, "The file has been saved."), (False, "图片已经保存在本地。")]:
        url = "https://example.com/airsnip-demo-repo"
        result = request("translate", text=source+"\n"+url, to_zh=to_zh)[0]["text"]
        text, link = result.splitlines()
        assert link == url
        print("translation", source, "=>", text, flush=True)
        assert text.strip() and text != source
    tex = r"\frac{x^2 + y^2}{2} = z"
    formula = request("preview", text=tex)[1]
    assert Image.open(io.BytesIO(formula)).width > 80
    fixture("formula.png", formula)
    result, preview = request("formula", [formula])
    print("LaTeX", result, "preview", len(preview), flush=True)
    assert "x" in result["text"] and "y" in result["text"] and preview
    print("offline worker ok", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        os.environ["APPDATA"] = tmp
        verify()
