# SPDX-License-Identifier: GPL-3.0-only
"""OCR-15 / PIN-7. One local computation. No GUI, clipboard or web access."""
import io
import json
import sys
import time

from archive import archive


def png(image):
    with io.BytesIO() as buf:
        image.save(buf, "PNG", compress_level=2)
        return buf.getvalue()


def preview(tex):
    # MathText only. Never pass OCR input to a TeX installation or shell.
    from matplotlib import rc_context
    from matplotlib.mathtext import math_to_image
    from matplotlib.font_manager import FontProperties

    source = tex.strip().strip("$").strip()
    if source.startswith((r"\(", r"\[")) and source.endswith((r"\)", r"\]")):
        source = source[2:-2]
    if not source or len(source) > 1200 or "$" in source:
        raise ValueError("math")
    with rc_context({"mathtext.fontset": "stix", "text.usetex": False}):
        with io.BytesIO() as buf:
            math_to_image("$" + source + "$", buf, format="png", dpi=150,
                          prop=FontProperties(size=23), color="#1e252f")
            return buf.getvalue()


def history(req, images):
    action = req["op"]
    opts = {"days": req["days"], "limit": req["limit"]}
    value = req.get("id")
    if action == "add":
        key = archive("add", (req["text"], images[0]), options=opts)
        return {"id": key}, b""
    if action == "edit":
        value = (req["text"], value)
    result = archive(action, value, options=opts)
    if action == "get":
        if not result:
            raise ValueError("missing")
        return {"text": result[0]}, result[1]
    return {"entries": [
        [key, time.strftime("%Y-%m-%d  %H:%M", time.localtime(stamp)), text, bool(star)]
        for key, stamp, text, star in result
    ]}, b""


def run(req, data):
    op = req["op"]
    if op in ("add", "edit", "list", "get", "star", "remove", "clear"):
        return history(req, data)
    if op == "xlsx":
        from openpyxl import Workbook
        book = Workbook()
        for i, row in enumerate(req["rows"], 1):
            for j, value in enumerate(row, 1):
                cell = book.active.cell(i, j, value)
                cell.data_type = "s"
        with io.BytesIO() as buf:
            book.save(buf)
            return {}, buf.getvalue()
    if op == "preview":
        return {}, preview(req["text"])
    import engines
    from PIL import Image

    if op == "translate":
        target = "en_zh" if req["to_zh"] else "zh_en"
        return {"text": engines.translate(req["text"], target)}, b""
    if op == "table":
        return {"rows": engines.table(req["blocks"])}, b""
    images = [Image.open(io.BytesIO(blob)) for blob in data]
    im = images[0]
    if op == "formula":
        tex = engines.formula(im)
        try:
            rendered = preview(tex)
        except Exception:
            rendered = b""
        return {"text": tex}, rendered
    if op == "qr":
        return {"text": engines.qr(im)}, b""
    if op == "compose":
        width = req["width"]
        if req["trim"]:
            images = [engines.trim(a, 0) for a in images]
        out = engines.montage(images, req["cols"], width, req["margin"], req["gap"],
                              req["labels"], req["bg"], req["radius"], req["shadow"])
        return {}, png(out)
    raise ValueError("unknown action")


def main():
    source = sys.stdin.buffer
    req = json.loads(source.readline())
    data = [source.read(size) for size in req.pop("lengths")]
    try:
        meta, blob = run(req, data)
    except Exception as error:
        # Don't put recognized text or paths in diagnostics.
        kind = "dimensions" if isinstance(error, ValueError) and str(error) == "dimensions" else type(error).__name__
        meta, blob = {"error": kind}, b""
    output = sys.stdout.buffer
    output.write(json.dumps(meta, ensure_ascii=True).encode("ascii") + b"\n")
    output.write(blob)


if __name__ == "__main__":
    main()
