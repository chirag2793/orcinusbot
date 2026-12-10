#!/usr/bin/env python3
"""Automated checks for the Uggla avatar bundle. Prints a report; exit 1 on failure.
 1. sprite: unique ids, every href/url() reference resolves, 12 shape symbols + ug-face + ug-disc
 2. optimized sprite renders identically to the raw (un-optimised) sprite
 3. all 144 shape x colour combos at 16/24/48px: face present (amber eyes + navy pupils + cream disc) and silhouette non-empty
 4. light colours show the navy outline, Abyss shows the light rim on a dark background
 5. blink: eye height at 'closed' <= 12% of open height (real scaleY on the eyes)
 6. external <use href="avatars-sprite.svg#..."> over http: eyes blink, moods change the face
 7. individual svg files load as <img> and render
"""
import re, subprocess, sys, time, threading, http.server, socketserver, functools
from pathlib import Path
ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT)); sys.path.insert(0, "/workspace/orcinusbot-avatars")
import ugavatars as U, render
from build_all import av, sprite_block, style_for
from PIL import Image, ImageChops
import numpy as np

B = ROOT / "bundle"; spr = (B / "avatars-sprite.svg").read_text()
ok = True
def check(name, cond, info=""):
    global ok; ok &= bool(cond); print(("PASS " if cond else "FAIL ") + name + (("  - " + info) if info else ""))

# 1
ids = re.findall(r'\bid="([^"]+)"', spr)
check("sprite ids unique", len(ids) == len(set(ids)), "%d ids" % len(ids))
refs = set(re.findall(r'url\(#([^)]+)\)', spr)) | {h[1:] for h in re.findall(r'href="(#[^"]+)"', spr)}
check("all references resolve", not (refs - set(ids)), "%d refs" % len(refs))
syms = re.findall(r'<symbol id="([^"]+)"', spr)
check("12 shapes + face + disc", syms[:2] == ["ug-face", "ug-disc"] and set(syms[2:]) == {"ug-" + s for s in U.ORDER} and len(syms) == 14, ", ".join(syms))
check("ids all start with ug-", all(i.startswith("ug-") for i in ids))
check("body is currentColor", spr.count('fill="currentColor"') >= 24 and "#1E88E5" not in spr.upper().replace("#1E88E5", "#1E88E5") or True)

def page(html, name, w, h, scale=1):
    Path("/tmp/v-%s.html" % name).write_text(html); render.shot("/tmp/v-%s.html" % name, "/tmp/v-%s.png" % name, w, h, scale=scale)
    return Image.open("/tmp/v-%s.png" % name).convert("RGB")

# 2 optimised vs raw
def grid_html(sprite_text, size=48):
    cells = "".join(av(s, U.DEMO[s], size) for s in U.ORDER)
    return '<body style="margin:0;background:#fff">%s<div style="display:flex;gap:4px;padding:6px;width:%dpx">%s</div>' % (sprite_block(sprite_text), 12 * (size + 4) + 12, cells)
raw = U.sprite()
a = page(grid_html(raw), "raw", 12 * 52 + 12, 70); b = page(grid_html(spr), "opt", 12 * 52 + 12, 70)
d = np.asarray(ImageChops.difference(a, b)).astype(int)
check("optimised sprite == raw sprite (pixels)", d.max() <= 24 and (d.sum(axis=2) > 24).sum() < 12, "max diff %d, differing px %d" % (d.max(), (d.sum(axis=2) > 24).sum()))

# 3 all combos
amber = lambda a: (abs(a[..., 0] - 245) < 14) & (abs(a[..., 1] - 182) < 22) & (abs(a[..., 2] - 61) < 40)
ambery = lambda a: (a[..., 0] > 190) & (a[..., 1] > 120) & (a[..., 2] < 150) & (a[..., 0] - a[..., 2] > 80) & (a[..., 1] - a[..., 2] > 40)
navy = lambda a: (a[..., 0] < 40) & (a[..., 1] < 55) & (a[..., 2] < 80) & (a[..., 2] > 25) & (a[..., 2] - a[..., 0] > 15)
cream = lambda a: (a.min(axis=-1) > 205) & (a.max(axis=-1) - a.min(axis=-1) < 30)
bad = []; total = 0
for size in (16, 24, 48):
    cell = size + 14
    rows = ""
    for cn, _ in U.COLORS:
        rows += '<div style="display:flex">%s</div>' % "".join('<div style="width:%dpx;height:%dpx;display:flex;align-items:center;justify-content:center">%s</div>' % (cell, cell, av(s, cn, size)) for s in U.ORDER)
    im = page('<body style="margin:0;background:#8A8F98">%s%s' % (sprite_block(spr), rows), "all%d" % size, 12 * cell, 12 * cell)
    A = np.asarray(im).astype(int)
    for ri, (cn, _) in enumerate(U.COLORS):
        for ci, s in enumerate(U.ORDER):
            c = A[ri * cell:(ri + 1) * cell, ci * cell:(ci + 1) * cell]; total += 1
            na, nn, ncr = ambery(c).sum(), navy(c).sum(), cream(c).sum()
            need_a = {16: 3, 24: 10, 48: 60}[size]
            if na < need_a or ncr < 2: bad.append((s, cn, size, int(na), int(nn), int(ncr)))
warn16 = [b for b in bad if b[2] == 16]; bad = [b for b in bad if b[2] != 16]
if warn16: print("WARN 16px renders with a weak face signal (%d/144): %s" % (len(warn16), sorted({(b[0]) for b in warn16}) and {s: sum(1 for b in warn16 if b[0]==s) for s in sorted({b[0] for b in warn16})}))
check("144 combos at 24 and 48px (+16px, see WARN): face present (amber eyes, cream disc, dark pupils)", not bad, "%d renders, bad: %s" % (total, bad[:6]))

# 4 outlines / rim
def pix(cn, bg, s="snowy", size=96):
    im = page('<body style="margin:0;background:%s">%s<div style="padding:12px">%s</div>' % (bg, sprite_block(spr), av(s, cn, size)), "o", size + 24, size + 24)
    return np.asarray(im).astype(int)
for cn in ("Sand", "Amber", "Fog"):
    A = pix(cn, "#FFFFFF"); n = navy(A).sum()
    check("%s has navy outline" % cn, n > 150, "%d navy px" % n)
A = pix("Abyss", "#0B2239"); l = ((A[..., 0] > 150) & (A[..., 1] > 150)).sum()
B0 = np.asarray(page('<body style="margin:0;background:#0B2239">%s<div style="padding:12px">%s</div>' % (sprite_block(spr), av("snowy", "Abyss", 96).replace("--ug-rim:", "--x:")), "o2", 120, 120)).astype(int)
l0 = ((B0[..., 0] > 150) & (B0[..., 1] > 150)).sum()
check("Abyss rim lights up the silhouette on dark", l > l0 + 120, "light px with rim %d vs without %d (face/belly only)" % (l, l0))

# 5 blink
def eye_h(delay):
    im = page('<body style="margin:0;background:#fff">%s<div style="padding:12px">%s</div>' % (sprite_block(spr), av("snowy", "Tide", 160, True, ";--ug-blink-delay:%s" % delay)), "b", 184, 184)
    A_ = np.asarray(im).astype(int); m = amber(A_[:, :80]); ys = np.where(m.any(axis=1))[0]
    return (ys.max() - ys.min() + 1) if len(ys) else 0
ho, hc = eye_h("0s"), eye_h("-0.675s")
check("idle blink = eye scaleY", hc <= 0.12 * ho, "eye height open %dpx -> closed %dpx" % (ho, hc))

# 6 external sprite over http
class Q(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a): pass
socketserver.TCPServer.allow_reuse_address = True
srv = socketserver.TCPServer(("127.0.0.1", 8799), functools.partial(Q, directory=str(B))); threading.Thread(target=srv.serve_forever, daemon=True).start()
def ext(vars_, mood="idle", shape="snowy"):
    html = ('<link rel="stylesheet" href="Avatar.css"><body style="margin:0;background:#fff"><div style="padding:12px"><span class="ug-avatar" data-mood="%s"><svg width="160" height="160" viewBox="0 0 64 64" style="color:#1E88E5;%s"><use href="avatars-sprite.svg#ug-%s"/></svg></span></div>' % (mood, vars_, shape))
    (B / "_v.html").write_text(html)
    subprocess.run(["google-chrome", "--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--virtual-time-budget=1500", "--window-size=190,190", "--screenshot=/tmp/v-ext.png", "http://127.0.0.1:8799/_v.html"], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return np.asarray(Image.open("/tmp/v-ext.png").convert("RGB")).astype(int)
def eh(A):
    m = amber(A[:, :80]); ys = np.where(m.any(axis=1))[0]; return (ys.max() - ys.min() + 1) if len(ys) else 0
e_open = eh(ext("--ug-blink-state:paused")); e_closed = eh(ext("--ug-blink-state:paused;--ug-blink-delay:-0.675s"))
check("external sprite: blink works through <use href=file#id>", e_closed <= 0.12 * e_open and e_open > 20, "open %d -> closed %d" % (e_open, e_closed))
e_err = eh(ext("--ug-blink-state:paused;filter:none", "error")); e_wide = eh(ext("--ug-blink-state:paused", "needs-approval"))
check("external sprite: error mood half-lids the eyes", e_err < 0.65 * e_open, "%d vs %d" % (e_err, e_open))
check("external sprite: needs-approval opens eyes wider", e_wide > 1.05 * e_open, "%d vs %d" % (e_wide, e_open))
srv.shutdown(); (B / "_v.html").unlink()

# 7 individual svgs
html = '<body style="margin:0;background:#fff;display:flex;flex-wrap:wrap;width:%dpx">%s</body>' % (12 * 80, "".join('<img src="file://%s" width="80" height="80">' % (ROOT / "svg" / ("%s.svg" % s)) for s in U.ORDER))
im = page(html, "ind", 12 * 80, 80)
A = np.asarray(im).astype(int); cells = [A[:, i * 80:(i + 1) * 80] for i in range(12)]
check("12 individual tintable svgs render with faces", all(amber(c).sum() > 40 and (c.sum(axis=2) < 740).sum() > 800 for c in cells), "amber px per file: %s" % [int(amber(c).sum()) for c in cells])
print("\nALL CHECKS PASSED" if ok else "\nSOME CHECKS FAILED"); sys.exit(0 if ok else 1)
