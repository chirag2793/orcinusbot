#!/usr/bin/env python3
"""shapes-sheet.png, picker-mockup.png, sizes.png - rendered from the real (SVGO-optimised) sprite."""
import base64, re, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT)); sys.path.insert(0, "/workspace/orcinusbot-avatars")
import ugavatars as U, render
from build_all import av, sprite_block, style_for, FONT_H, FONT_B
from PIL import Image

SPR = (ROOT / "bundle" / "avatars-sprite.svg").read_text()
LOGO = base64.b64encode(open("/workspace/uggla-logo/final/svg/uggla-symbol-light.svg", "rb").read()).decode()
LOGO_D = base64.b64encode(open("/workspace/uggla-logo/final/svg/uggla-symbol-dark.svg", "rb").read()).decode()

# ------------------------------------------------------------------ sheet 1
def sheet1():
    cards = ""
    for s in U.ORDER:
        cn = U.DEMO[s]
        cards += f'''<div class="card"><div class="av">{av(s, cn, 220)}</div><div class="nm">{U.SHAPES[s]["label"]}</div>
        <div class="ds">{U.SHAPES[s]["desc"]}</div><div class="cc"><i style="background:{U.CMAP[cn]}"></i>{cn}</div></div>'''
    pal = "".join(f'<i title="{n}" style="background:{h}"></i>' for n, h in U.COLORS)
    html = f'''<html><head><meta charset="utf-8"><style>
*{{box-sizing:border-box}}body{{margin:0;width:1600px;background:#E8EEF3;font-family:{FONT_B};color:#0B2239}}
.hd{{display:flex;align-items:center;gap:22px;padding:40px 64px 8px}}.hd img{{height:78px}}
h1{{margin:0;font:600 40px {FONT_H};letter-spacing:-.6px}}.tag{{margin-top:6px;color:#4A6378;font-size:18px}}
.pal{{margin-left:auto;display:flex;gap:7px}}.pal i{{width:30px;height:30px;border-radius:10px;box-shadow:inset 0 0 0 1px rgba(0,0,0,.1)}}
.grid{{display:grid;grid-template-columns:repeat(4,1fr);gap:24px;padding:26px 64px 56px}}
.card{{background:#fff;border-radius:28px;padding:22px 18px 20px;text-align:center;box-shadow:0 1px 0 #D3DEE6,0 14px 30px -20px rgba(11,34,57,.45)}}
.av{{width:220px;height:220px;margin:0 auto}}.av svg{{display:block}}
.nm{{font:600 26px {FONT_H};margin-top:10px}}.ds{{font-size:13.5px;color:#587083;min-height:36px;margin:3px 6px 0;line-height:1.35}}
.cc{{margin-top:8px;display:inline-flex;gap:8px;align-items:center;font-weight:700;font-size:13px;color:#42596B}}.cc i{{width:12px;height:12px;border-radius:4px;display:inline-block}}
</style></head><body>{sprite_block(SPR)}
<div class="hd"><img src="data:image/svg+xml;base64,{LOGO}"><div><h1>Uggla avatars</h1><div class="tag">12 owl shapes - one shared owl face - night and forest theme - tint with any of the 12 colors</div></div><div class="pal">{pal}</div></div>
<div class="grid">{cards}</div></body></html>'''
    Path("/tmp/ug-sheet1.html").write_text(html)
    render.shot("/tmp/ug-sheet1.html", str(ROOT / "shapes-sheet.png"), 1600, 1400)

# ------------------------------------------------------------------ sheet 2
def sheet2():
    SEL_S, SEL_C = "tufts", "Lagoon"
    tiles = ""
    for s in U.ORDER:
        on = s == SEL_S
        tiles += f'<div class="tile{" on" if on else ""}"><div class="ti">{av(s, SEL_C, 54)}</div><span>{U.SHAPES[s]["label"]}</span></div>'
    chips = ""
    for n, h in U.COLORS:
        on = n == SEL_C
        chk = '<svg viewBox="0 0 24 24" width="20" height="20"><path d="M6 12.5l4 4 8-9" fill="none" stroke="%s" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg>' % (U.NAVY if n in U.LIGHT else "#fff")
        ring = ' box-shadow:inset 0 0 0 1.5px rgba(11,34,57,.35)' if n in U.LIGHT else ""
        chips += f'<div class="chip{" on" if on else ""}" title="{n}" style="--c:{h}">{chk if on else ""}</div>'
    stars = "".join(f'<i style="left:{x}%;top:{y}%;width:{r}px;height:{r}px;opacity:{o}"></i>' for x, y, r, o in
                    ((8, 18, 3, .8), (18, 52, 2, .5), (27, 12, 2, .6), (36, 40, 3, .7), (55, 14, 2, .5), (64, 46, 2, .6), (74, 20, 3, .8), (88, 38, 2, .5), (92, 12, 2, .7), (46, 60, 2, .4)))
    html = f'''<html><head><meta charset="utf-8"><style>
*{{box-sizing:border-box}}body{{margin:0;width:1200px;height:1160px;display:flex;align-items:center;justify-content:center;font-family:{FONT_B};color:#0B2239;
background:radial-gradient(900px 600px at 70% 0%,#143B5F 0%,#0B2239 55%,#071827 100%);position:relative;overflow:hidden}}
.forest{{position:absolute;left:0;right:0;bottom:0;height:300px;opacity:.55}}
.modal{{position:relative;width:780px;background:#FBFAF6;border-radius:34px;overflow:hidden;box-shadow:0 50px 100px -30px rgba(0,0,0,.7),0 0 0 1px rgba(244,241,234,.08)}}
.top{{position:relative;height:250px;background:linear-gradient(175deg,#10304F 0%,#0B2239 80%);display:flex;align-items:center;justify-content:center;overflow:hidden}}
.stars i{{position:absolute;border-radius:50%;background:#F4F1EA}}
.top h2{{position:absolute;left:34px;top:26px;margin:0;font:600 17px {FONT_H};color:#F4F1EA;letter-spacing:.02em}}
.top p{{position:absolute;left:34px;top:54px;margin:0;font-size:13px;color:#8FA9BD}}
.x{{position:absolute;right:24px;top:22px;width:34px;height:34px;border-radius:50%;border:1.5px solid rgba(244,241,234,.28);color:#F4F1EA;display:flex;align-items:center;justify-content:center;font-size:16px}}
.halo{{position:absolute;width:300px;height:300px;border-radius:50%;background:radial-gradient(closest-side,rgba(245,182,61,.20),rgba(245,182,61,0));top:-10px}}
.big{{position:relative;width:168px;height:168px;margin-top:16px}}
.side{{position:absolute;right:40px;bottom:30px;display:flex;align-items:flex-end;gap:12px;color:#8FA9BD;font-size:11px;font-weight:700;text-align:center}}
.side div{{display:flex;flex-direction:column;align-items:center;gap:5px}}
.ridge{{position:absolute;left:0;bottom:-1px;width:100%}}
.body{{padding:22px 40px 8px}}
.lab{{display:flex;align-items:center;gap:10px;margin:0 0 10px;font:600 13px {FONT_H};letter-spacing:.06em;text-transform:uppercase;color:#4A6378}}
.lab b{{width:22px;height:22px;border-radius:50%;background:#0B2239;color:#F5B63D;display:flex;align-items:center;justify-content:center;font-size:12px}}
.lab em{{margin-left:auto;font-style:normal;text-transform:none;letter-spacing:0;font-weight:600;font-size:14px;color:#0E7F8A}}
.field{{height:56px;border-radius:16px;background:#fff;border:2px solid #0E9AA7;box-shadow:0 0 0 5px rgba(14,154,167,.14);display:flex;align-items:center;padding:0 20px;font:500 20px {FONT_B}}}
.field u{{display:inline-block;width:2px;height:24px;background:#0E9AA7;margin-left:2px;text-decoration:none}}
.field small{{margin-left:auto;font-size:13px;color:#7F94A5;font-weight:700}}
.sec{{margin-top:22px}}
.tiles{{display:grid;grid-template-columns:repeat(6,1fr);gap:10px}}
.tile{{height:98px;border-radius:20px;background:#EFF3F6;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:2px;font-size:12px;font-weight:700;color:#5A7385;border:2px solid transparent}}
.tile .ti{{width:54px;height:54px}}.tile .ti svg{{display:block}}.tile.on{{background:#E3F4F5;border-color:#0E9AA7;color:#0B6C77}}
.chips{{display:grid;grid-template-columns:repeat(12,1fr);gap:9px}}
.chip{{aspect-ratio:1;border-radius:50%;background:var(--c);display:flex;align-items:center;justify-content:center;box-shadow:inset 0 0 0 1px rgba(11,34,57,.12)}}
.chip.on{{outline:3px solid #0B2239;outline-offset:3px}}
.foot{{margin-top:24px;padding:20px 40px 26px;border-top:1px solid #E3E8EC;display:flex;align-items:center;gap:12px;background:#F3F5F4}}
.hint{{font-size:14px;color:#6E8497;font-weight:600}}
.btn{{height:52px;border-radius:26px;padding:0 28px;display:flex;align-items:center;font:600 17px {FONT_H}}}
.ghost{{margin-left:auto;color:#2C4A60;border:1.5px solid #CCD8E0;background:#fff}}.pri{{background:#F5B63D;color:#0B2239;box-shadow:0 10px 20px -10px rgba(245,182,61,.9)}}
</style></head><body>{sprite_block(SPR)}
<svg class="forest" viewBox="0 0 1200 300" preserveAspectRatio="none"><path fill="#06131F" d="M0 300V210L30 130 60 210 80 160 110 230 140 120 175 230 200 170 235 240 270 150 300 240 330 190 360 250 400 140 440 250 470 200 500 260 540 170 580 260 620 200 650 250 690 120 730 250 760 190 800 260 840 150 880 250 910 200 950 270 990 140 1030 260 1060 210 1100 270 1140 180 1170 250 1200 200V300Z"/></svg>
<div class="modal"><div class="top"><div class="stars">{stars}</div><div class="halo"></div>
<h2>Create a bot</h2><p>Pick an owl, then give it a color.</p><div class="x">&#10005;</div>
<div class="big">{av(SEL_S, SEL_C, 168)}</div>
<div class="side"><div>{av(SEL_S, SEL_C, 48)}48</div><div>{av(SEL_S, SEL_C, 24)}24</div><div>{av(SEL_S, SEL_C, 16)}16</div></div>
<svg class="ridge" viewBox="0 0 780 34" preserveAspectRatio="none" height="34"><path fill="#FBFAF6" d="M0 34V22L20 8 40 22 58 4 78 22 100 10 120 22 150 2 180 22 205 8 230 22 262 6 292 22 320 10 350 22 380 0 410 22 440 8 470 22 500 4 530 22 560 10 590 22 620 2 650 22 680 8 710 22 742 6 780 22V34Z"/></svg></div>
<div class="body">
<div class="lab"><b>1</b>Name</div><div class="field">Harbor<u></u><small>6 / 32</small></div>
<div class="sec"><div class="lab"><b>2</b>Shape<em>{U.SHAPES[SEL_S]["label"]}</em></div><div class="tiles">{tiles}</div></div>
<div class="sec"><div class="lab"><b>3</b>Color<em>{SEL_C}</em></div><div class="chips">{chips}</div></div></div>
<div class="foot"><div class="hint">The avatar blinks when your bot is idle.</div><div class="btn ghost">Cancel</div><div class="btn pri">Create bot</div></div></div></body></html>'''
    Path("/tmp/ug-sheet2.html").write_text(html)
    render.shot("/tmp/ug-sheet2.html", str(ROOT / "picker-mockup.png"), 1200, 1160, scale=2)

# ------------------------------------------------------------------ sheet 3
def zoom16():
    """real 16/24px raster of all 12 shapes, magnified with nearest-neighbour so pixels are visible"""
    out = {}
    for tag, bg in (("l", "#F8FAFB"), ("d", "#0B2239")):
        for size, k in ((16, 6), (24, 4)):
            cells = "".join(av(s, U.DEMO[s] if not (tag == "d" and U.DEMO[s] == "Abyss") else "Abyss", size) for s in U.ORDER)
            Path("/tmp/z.html").write_text(f'<body style="margin:0;background:{bg}">{sprite_block(SPR)}<div style="display:flex;gap:4px;padding:4px;width:{12*(size+4)+8}px">{cells}</div>')
            render.shot("/tmp/z.html", "/tmp/z.png", 12 * (size + 4) + 8, size + 8)
            im = Image.open("/tmp/z.png").convert("RGB"); im = im.resize((im.width * k, im.height * k), Image.Resampling.NEAREST)
            p = f"/tmp/z-{tag}-{size}.png"; im.save(p); out[(tag, size)] = base64.b64encode(open(p, "rb").read()).decode()
    return out

def sheet3():
    Z = zoom16()
    def panel(tag, bg, fg):
        rows = ""
        for size in (16, 24, 48):
            cells = "".join(f'<div class="c">{av(s, U.DEMO[s], size)}</div>' for s in U.ORDER)
            rows += f'<div class="r"><span class="rl">{size}px</span>{cells}</div>'
        names = "".join(f'<div class="c nmx">{U.SHAPES[s]["label"]}</div>' for s in U.ORDER)
        zoom = "".join(f'<div class="zm"><span class="rl">{sz}px, magnified</span><img src="data:image/png;base64,{Z[(tag, sz)]}"></div>' for sz in (16, 24))
        return f'<div class="p" style="background:{bg};color:{fg}"><h3>{"Light" if tag=="l" else "Dark"} background</h3><div class="r"><span class="rl"></span>{names}</div>{rows}{zoom}</div>'
    blink = "".join(f'<div class="bf">{av("snowy", "Tide", 88, True, ";--ug-blink-delay:%s" % d)}<span>{l}</span></div>' for l, d in (("open", "0s"), ("closing", "-0.645s"), ("closed", "-0.675s"), ("opening", "-0.72s")))
    rim = "".join(f'<div class="bf"><div class="rb">{av("tufts", "Abyss", 88, True, "" if on else ";--ug-rim:0")}</div><span>{lab}</span></div>' for lab, on in (("Abyss with rim", True), ("without rim (old problem)", False)))
    html = f'''<html><head><meta charset="utf-8"><style>
*{{box-sizing:border-box}}body{{margin:0;width:1700px;font-family:{FONT_B};background:#E8EEF3}}
.two{{display:flex}}.p{{width:850px;padding:26px 28px 24px}}.p h3{{margin:0 0 14px;font:600 20px {FONT_H}}}
.r{{display:flex;align-items:center;gap:8px;margin-bottom:12px}}.rl{{width:96px;font-size:11px;font-weight:700;opacity:.7}}
.c{{width:52px;display:flex;justify-content:center}}.c svg{{display:block}}.nmx{{font-size:9.5px;font-weight:700;opacity:.7;text-align:center}}
.zm{{margin-top:14px}}.zm img{{display:block;image-rendering:pixelated;margin-top:4px;max-width:100%}}
.low{{display:flex;gap:40px;padding:22px 34px 34px;align-items:flex-start}}.low h4{{margin:0 0 10px;font:600 16px {FONT_H};color:#0B2239}}
.bfs{{display:flex;gap:26px}}.bf{{display:flex;flex-direction:column;align-items:center;gap:8px;font-size:12px;font-weight:700;color:#4A6378}}
.rb{{background:#0B2239;border-radius:20px;padding:14px}}.bf svg{{display:block}}
</style></head><body>{sprite_block(SPR)}
<div class="two">{panel("l", "#F8FAFB", "#0B2239")}{panel("d", "#0B2239", "#E8EEF3")}</div>
<div class="low"><div><h4>Real eye blink (same animation as idle, paused at four times)</h4><div class="bfs">{blink}</div></div>
<div><h4>Abyss on a dark background</h4><div class="bfs">{rim}</div></div></div></body></html>'''
    Path("/tmp/ug-sheet3.html").write_text(html)
    render.shot("/tmp/ug-sheet3.html", str(ROOT / "sizes.png"), 1700, 700)

if __name__ == "__main__":
    which = sys.argv[1:] or ["1", "2", "3"]
    if "1" in which: sheet1()
    if "2" in which: sheet2()
    if "3" in which: sheet3()
    print("ok")
