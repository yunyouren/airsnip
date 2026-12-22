# SPDX-License-Identifier: GPL-3.0-only
"""Development only. Exercise the standalone worker in a clean app folder."""
import sys, subprocess, json
from pathlib import Path
root=Path(sys.argv[1]).resolve()
def check(op, data=b'', **opts):
    header=json.dumps(dict(op=op,lengths=[len(data)],**opts)).encode()
    r=subprocess.run([root/'airsnip-engine.exe'],input=header+b'\n'+data,cwd=root,capture_output=True,timeout=55)
    print(op, r.returncode, r.stderr[:180],flush=True)
    m,_,blob=r.stdout.partition(b'\n')
    print(m[:300],len(blob),flush=True)
    return m,blob
url='https://example.com/airsnip-demo-repo'
a,_=check("translate",text="The file has been saved.\n"+url,to_zh=True)
b,_=check("translate",text="图片已经保存在本地。\n"+url,to_zh=False)
c,blob=check('formula',Path(sys.argv[2]).read_bytes())
if blob: (root.parent/'native-math.png').write_bytes(blob)
_,preview=check("preview",text=r"\int_0^1 x^2 \, dx = \frac{1}{3}")
assert url.encode() in a and url.encode() in b
assert "保存" in json.loads(a)['text'] and "saved" in json.loads(b)['text'].lower()
assert b"frac" in c and b"x" in c and b"y" in c and b"z" in c and blob and preview
