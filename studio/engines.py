# SPDX-License-Identifier: GPL-3.0-only
"""Offline engines used by the native result window. No UI or desktop state."""
import io
from pathlib import Path
import re
import sys

from PIL import Image, ImageOps, ImageDraw, ImageFont, ImageFilter, ImageChops

ROOT = Path(__file__).resolve().parents[1]
MODELS = ROOT / "models"
URL = re.compile(r"(https?://[^\s<>]+)")


def translate(text, lang):
    import sentencepiece as sp
    import ctranslate2 as ct

    model = MODELS / f"translate-{lang}-1_9"
    tokenizer = sp.SentencePieceProcessor(model_file=str(model / "sentencepiece.model"))
    engine = ct.Translator(str(model / "model"), device="cpu", intra_threads=4)

    def sentence(part):
        if not part.strip() or URL.fullmatch(part):
            return part
        pieces = tokenizer.encode(part, out_type=str)
        chunks = []
        while pieces:
            n = min(200, len(pieces))
            if n < len(pieces):
                n = next((i for i in range(n, 80, -1) if pieces[i-1] in ".!?。！？,，"), n)
            out = engine.translate_batch([pieces[:n]], beam_size=3, max_decoding_length=512)[0]
            chunks.append("".join(out.hypotheses[0]).replace("▁", " ").strip())
            pieces = pieces[n:]
        result = " ".join(chunks)
        if lang == "en_zh":
            result = re.sub(r" +([，。！？：；、）])", r"\1", result)
            result = re.sub(r"(?<=[一-鿿]) +(?=[一-鿿])", "", result)
        return (" " if part[0].isspace() else "") + result + (" " if part[-1].isspace() else "")

    return "\n".join("".join(sentence(p) for p in URL.split(line)) for line in text.splitlines())


def formula(im):
    from rapid_latex_ocr import LaTeXOCR
    folder=Path(sys.prefix)/'Lib/site-packages/rapid_latex_ocr/models'
    paths=[folder/x for x in ('image_resizer.onnx','encoder.onnx','decoder.onnx','tokenizer.json')]
    if not all(x.is_file() for x in paths): raise ValueError('缺少公式模型，请修复本地安装')
    mono=ImageOps.grayscale(im)
    if mono.resize((1,1)).getpixel((0,0))<128: mono=ImageOps.invert(mono)
    img=ImageOps.expand(ImageOps.autocontrast(mono),12,255).convert('RGB')
    buf=io.BytesIO()
    img.save(buf,'PNG')
    return LaTeXOCR(image_resizer_path=paths[0],encoder_path=paths[1],decoder_path=paths[2],tokenizer_json=paths[3])(buf.getvalue())[0]

def qr(im):
    import zxingcpp
    return '\n'.join(x.text for x in zxingcpp.read_barcodes(im))

def table(blocks):
    rows=[]
    for b in sorted(blocks,key=lambda b:sum(y for x,y in b['box'])):
        pts=b['box']
        cy=sum(y for x,y in pts)/4
        ht=max(y for x,y in pts)-min(y for x,y in pts)
        if not rows or abs(cy-rows[-1][0])>max(ht*.55,3): rows.append((cy,[]))
        rows[-1][1].append((min(x for x,y in pts),b['text']))
    if not rows:return []
    anchors=sorted(x for x,t in max(rows,key=lambda r:len(r[1]))[1])
    result=[]
    for _,cells in rows:
        row=['']*len(anchors)
        for x,t in sorted(cells):
            i=min(range(len(anchors)),key=lambda k:abs(anchors[k]-x))
            row[i]=(row[i]+' '+t).strip()
        result.append(row)
    return result

def montage(images,cols,width,margin,gap,labels,bg,radius,shadow):
    # Check dimensions before allocating a resized image (including after trimming).
    heights = [max(1,round(im.height*width/im.width)) if width else im.height for im in images]
    widest = width or max(im.width for im in images)
    cols = min(cols or len(images),len(images))
    rows = (len(images)+cols-1)//cols
    height = max(heights)+(36 if labels else 0)
    size = (2*margin+cols*widest+(cols-1)*gap,2*margin+rows*height+(rows-1)*gap)
    if size[0]*size[1]>65_000_000:
        raise ValueError("dimensions")
    cells=[]
    for im in images:
        frame=im.convert('RGBA')
        if width:frame=frame.resize((width,max(1,round(im.height*width/im.width))),Image.Resampling.LANCZOS)
        cells.append(frame)
    w, h = widest, height
    canvas=Image.new('RGBA',size,bg)
    for i,im in enumerate(cells):
        x=margin+(i%cols)*(w+gap)+(w-im.width)//2
        y=margin+(i//cols)*(h+gap)
        mask=Image.new('L',im.size)
        ImageDraw.Draw(mask).rounded_rectangle((0,0,im.width-1,im.height-1),radius,fill=255)
        im.putalpha(ImageChops.multiply(mask,im.getchannel('A')))
        if shadow:
            shade=Image.new('RGBA',(im.width+32,im.height+32))
            shade.paste((0,0,0,86),(16,16,im.width+16,im.height+16),mask)
            canvas.alpha_composite(shade.filter(ImageFilter.GaussianBlur(6)),(x-16,y-12))
        canvas.alpha_composite(im,(x,y))
        if labels:
            color = Image.new("RGB",(1,1),bg).convert("L").getpixel((0,0))
            ink = "#162636" if color > 128 else "white"
            label=chr(97+i) if i<26 else str(i+1)
            ImageDraw.Draw(canvas).text((x+im.width//2,y+h-20),f'({label})',font=ImageFont.truetype('arial.ttf',22),fill=ink,anchor='mm')
    return canvas

def trim(im,pad):
    rgb=im.convert('RGB')
    box=ImageOps.invert(rgb).convert('L').point(lambda n:255 if n>10 else 0).getbbox()
    return ImageOps.expand(im.crop(box) if box else im.copy(),pad,'white')
