#!/usr/bin/env python3
"""Build everything for the Uggla avatar system:
   svg/ (tintable per-shape files + examples), bundle/ (sprite, Avatar.tsx/css, types, json, demo, README), sheets, zip."""
import json, os, re, shutil, subprocess, sys, zipfile
from pathlib import Path
ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT)); sys.path.insert(0, "/workspace/orcinusbot-avatars")
import ugavatars as U
import render

BUNDLE = ROOT / "bundle"; SVGDIR = ROOT / "svg"
def cid(name): return name.lower().replace(" ", "-")

# ------------------------------------------------------------------ avatar.json
def build_json():
    data = {
        "version": 1, "name": "Uggla avatars", "viewBox": "0 0 64 64",
        "spritePrefix": "ug-", "defaultSpriteUrl": "/avatars-sprite.svg",
        "tokens": {"cream": U.CREAM, "navy": U.NAVY, "eye": U.AMBER, "pupil": U.NAVY, "beak": U.AMBER},
        "face": "uggla-owl-v1: two round amber eyes with round navy pupils and a small amber beak, drawn once as #ug-face on a cream facial disc (#ug-disc, two overlapping circles forming a V-brow)",
        "shapes": [{"id": s, "name": U.SHAPES[s]["label"], "description": U.SHAPES[s]["desc"]} for s in U.ORDER],
        "colors": [{"id": cid(n), "name": n, "hex": h, "outline": n in U.LIGHT, "rim": n in U.RIM} for n, h in U.COLORS],
        "moods": ["idle", "thinking", "working", "needs-approval", "error"],
        "default": {"shape": "snowy", "color": "tide", "mood": "idle"},
    }
    (ROOT / "avatar.json").write_text(json.dumps(data, indent=2) + "\n")
    return data

# ------------------------------------------------------------------ sprite
def svgo(src_text, dest):
    raw = dest.with_suffix(".raw.svg"); raw.write_text(src_text); before = raw.stat().st_size
    cfg = dest.parent / "_svgo.config.mjs"
    cfg.write_text('''export default { plugins: [ { name: "preset-default", params: { overrides: {
  cleanupIds: false, removeHiddenElems: false, removeUselessStrokeAndFill: false, convertPathData: false,
  removeViewBox: false, removeTitle: false, mergePaths: false, collapseGroups: false, inlineStyles: false } } } ] };\n''')
    subprocess.run(["npx", "--yes", "svgo", "--config", str(cfg), "-i", str(raw), "-o", str(dest)], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raw.unlink(); cfg.unlink()
    return before, dest.stat().st_size

def build_sprite():
    BUNDLE.mkdir(exist_ok=True)
    return svgo(U.sprite(), BUNDLE / "avatars-sprite.svg")

# ------------------------------------------------------------------ individual tintable svgs
def standalone(sid, color_hex=None, name=None, size=64):
    """self-contained svg: <style> + defs (face, disc, shape symbol) + one <use>. tintable via CSS `color`."""
    inner = U.sprite_inner()
    # keep only what this shape needs
    keep = ["ug-face", "ug-disc", "ug-" + sid]
    syms = re.findall(r'<symbol id="([^"]+)".*?</symbol>', inner, re.S)
    out = ""
    for m in re.finditer(r'<symbol id="([^"]+)".*?</symbol>', inner, re.S):
        if m.group(1) in keep: out += m.group(0)
    st = ""
    if color_hex:
        st = "color:%s" % color_hex
        if name in U.LIGHT: st += ";--ug-rim-color:%s;--ug-rim:2.4;--ug-line-color:%s;--ug-line:1" % (U.NAVY, U.NAVY)
        if name in U.RIM: st += ";--ug-rim-color:rgba(244,241,234,.85);--ug-rim:2.8"
    attrs = ' color="#1E88E5"' if not color_hex else ""
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="-3 -3 70 70" width="%d" height="%d" role="img" aria-label="%s"%s%s>'
            '<style>%s</style><defs>%s</defs><use href="#ug-%s"/></svg>\n') % (
        size, size, U.SHAPES[sid]["label"], attrs, (' style="%s;--ug-blink-state:running"' % st) if st else "", U.SPRITE_CSS, out, sid)

def build_individual():
    SVGDIR.mkdir(exist_ok=True); (SVGDIR / "examples").mkdir(exist_ok=True)
    for sid in U.ORDER:
        (SVGDIR / ("%s.svg" % sid)).write_text(standalone(sid))
        n = U.DEMO[sid]
        (SVGDIR / "examples" / ("%s-%s.svg" % (sid, cid(n)))).write_text(standalone(sid, U.CMAP[n], n))

# ------------------------------------------------------------------ types
def build_types(data):
    shapes = [s["id"] for s in data["shapes"]]; colors = data["colors"]; moods = data["moods"]
    q = lambda l: ", ".join('"%s"' % x for x in l)
    pal = "\n".join('  "%s": { name: "%s", hex: "%s", outline: %s, rim: %s },' % (
        c["id"], c["name"], c["hex"], str(c["outline"]).lower(), str(c["rim"]).lower()) for c in colors)
    meta = "\n".join('  { id: "%s", name: "%s", description: "%s" },' % (s["id"], s["name"], s["description"]) for s in data["shapes"])
    txt = f'''/**
 * Uggla avatar types and palette.
 * Generated from avatar.json by build_all.py. Do not edit by hand.
 */
export const AVATAR_SHAPES = [
  {q(shapes)},
] as const;

export const AVATAR_COLOR_IDS = [
  {q([c["id"] for c in colors])},
] as const;

export const AVATAR_MOODS = [
  {q(moods)},
] as const;

export type AvatarShape = (typeof AVATAR_SHAPES)[number];
export type AvatarColor = (typeof AVATAR_COLOR_IDS)[number];
export type AvatarMood = (typeof AVATAR_MOODS)[number];

/** What a bot stores. Nothing else is needed to draw its avatar. */
export type BotAvatar = {{
  shape: AvatarShape;
  color: AvatarColor;
  mood: AvatarMood;
}};

export type AvatarPaletteEntry = {{
  name: string;
  hex: string;
  /** Light colors (Sand, Amber, Fog): navy outline on the silhouette and facial disc. */
  outline: boolean;
  /** Very dark colors (Abyss): light rim so the avatar never vanishes on dark backgrounds. */
  rim: boolean;
}};

export const AVATAR_COLORS: Record<AvatarColor, AvatarPaletteEntry> = {{
{pal}
}};

export const AVATAR_SHAPE_META: ReadonlyArray<{{ id: AvatarShape; name: string; description: string }}> = [
{meta}
];

export const AVATAR_TOKENS = {json.dumps(data["tokens"])} as const;

export const AVATAR_DEFAULT: BotAvatar = {{ shape: "snowy", color: "tide", mood: "idle" }};
'''
    (BUNDLE / "avatar-types.ts").write_text(txt)

# ------------------------------------------------------------------ Avatar.tsx / Avatar.css
AVATAR_TSX = r'''/**
 * Uggla bot avatar. Dependency-free apart from React.
 *
 *   import { Avatar } from "./Avatar";
 *   import "./Avatar.css";
 *
 *   <Avatar shape="snowy" color="tide" size={48} mood="idle" title="Harbor" />
 *
 * A bot stores just { shape, color, mood }.
 * Serve avatars-sprite.svg at /avatars-sprite.svg, or pass `spriteUrl`.
 */
import type { CSSProperties } from "react";
import {
  AVATAR_COLORS,
  AVATAR_SHAPE_META,
  type AvatarColor,
  type AvatarMood,
  type AvatarShape,
} from "./avatar-types";

export type { AvatarColor, AvatarMood, AvatarShape, BotAvatar } from "./avatar-types";
export {
  AVATAR_COLORS,
  AVATAR_DEFAULT,
  AVATAR_MOODS,
  AVATAR_SHAPES,
  AVATAR_SHAPE_META,
} from "./avatar-types";

export const DEFAULT_SPRITE_URL = "/avatars-sprite.svg";
const NAVY = "#0B2239";
const LIGHT_RIM = "rgba(244,241,234,.85)";

export type AvatarProps = {
  shape: AvatarShape;
  color: AvatarColor;
  size?: number;
  mood?: AvatarMood;
  /** Accessible name, usually the bot's name. Falls back to "<Shape> owl, <Color>". */
  title?: string;
  /** Where the sprite lives. Default "/avatars-sprite.svg". */
  spriteUrl?: string;
  /** Force the light rim on or off. Default: on only for Abyss. */
  rim?: boolean;
  className?: string;
};

const cx = (...p: Array<string | false | undefined>) => p.filter(Boolean).join(" ");

export function Avatar({
  shape,
  color,
  size = 48,
  mood = "idle",
  title,
  spriteUrl = DEFAULT_SPRITE_URL,
  rim,
  className,
}: AvatarProps) {
  const pal = AVATAR_COLORS[color];
  const shapeName = AVATAR_SHAPE_META.find((s) => s.id === shape)?.name ?? shape;
  const label = title ?? `${shapeName} owl, ${pal.name}`;

  // Strokes are in 64-unit space: keep the visible line about 1px at every size.
  const stroke = Math.max(2.2, 128 / size);
  const vars: Record<string, string | number> = {};
  if (pal.outline) {
    vars["--ug-rim-color"] = NAVY;
    vars["--ug-rim"] = stroke;
    vars["--ug-line-color"] = NAVY;
    vars["--ug-line"] = Math.min(2.4, Math.max(0.9, 48 / size));
  } else if (rim ?? pal.rim) {
    vars["--ug-rim-color"] = LIGHT_RIM;
    vars["--ug-rim"] = stroke;
  }

  const style = { width: size, height: size, color: pal.hex, ...vars } as CSSProperties;

  return (
    <span
      className={cx("ug-avatar", className)}
      data-mood={mood}
      data-shape={shape}
      data-color={color}
      style={{ width: size, height: size }}
    >
      <svg width={size} height={size} viewBox="0 0 64 64" role="img" aria-label={label} style={style}>
        <use href={`${spriteUrl}#ug-${shape}`} />
      </svg>
    </span>
  );
}

export default Avatar;
'''

AVATAR_CSS = '''/* Uggla avatar moods. Import once: import "./Avatar.css";
 *
 * Eye and pupil motion lives INSIDE the sprite (blink, glance, scan). This file only sets
 * custom properties that the sprite reads (they inherit through <use>), plus a few
 * wrapper effects (bob, badge dot). Idle blink = real eyelid-style scaleY of the eyes. */

.ug-avatar {
  position: relative;
  display: inline-flex;
  flex-shrink: 0;
  line-height: 0;
  vertical-align: middle;
}
.ug-avatar > svg { display: block; overflow: visible; }

/* idle: eyes blink (single blink, then a double blink, 9 s loop). Nothing to set. */

/* thinking: eyes narrow slightly, pupils drift up and sideways. */
.ug-avatar[data-mood="thinking"] > svg {
  --ug-look: ug-glance;
  --ug-look-dur: 3.6s;
  --ug-ey: 0.9;
}

/* working: pupils scan side to side quickly, a small bob. Blinks keep running. */
.ug-avatar[data-mood="working"] > svg {
  --ug-look: ug-scan;
  --ug-look-dur: 0.9s;
  animation: ug-bob 1.1s ease-in-out infinite;
}
@keyframes ug-bob { 0%, 100% { transform: translateY(0); } 50% { transform: translateY(-4%); } }

/* needs-approval: eyes open wide, plus a pulsing badge dot at the top-right. */
.ug-avatar[data-mood="needs-approval"] > svg { --ug-ex: 1.1; --ug-ey: 1.12; }
.ug-avatar[data-mood="needs-approval"]::after,
.ug-avatar[data-mood="error"]::after {
  content: "";
  position: absolute;
  top: -2%;
  right: -2%;
  width: 20%;
  height: 20%;
  min-width: 7px;
  min-height: 7px;
  box-sizing: border-box;
  border-radius: 50%;
  background: #F5B63D;
  /* double ring (navy + cream) so the dot reads on any body colour and any background */
  box-shadow: 0 0 0 1.5px #0B2239, 0 0 0 3px #F4F1EA;
  pointer-events: none;
}
.ug-avatar[data-mood="needs-approval"]::after { animation: ug-pulse 1.2s ease-in-out infinite; }
@keyframes ug-pulse { 0%, 100% { transform: scale(1); } 50% { transform: scale(1.22); } }

/* error: half-lidded eyes, pupils sunk, no blinking, red badge dot (static). */
.ug-avatar[data-mood="error"] > svg {
  --ug-ey: 0.5;
  --ug-py: 1.2px;
  --ug-blink-state: paused;
  filter: saturate(0.75);
}
.ug-avatar[data-mood="error"]::after { background: #E5484D; }

@media (prefers-reduced-motion: reduce) {
  .ug-avatar > svg, .ug-avatar::after { animation: none !important; }
}
'''

# ------------------------------------------------------------------ demo.html + sheets (shared helpers)
FONT_H = "'Sora','DM Sans',sans-serif"; FONT_B = "'DM Sans','Nunito',sans-serif"

def style_for(cname, size, frozen=True, extra=""):
    hexv = U.CMAP[cname]; stroke = max(2.2, 128 / size)
    st = "color:%s;overflow:visible" % hexv
    if cname in U.LIGHT: st += ";--ug-rim-color:%s;--ug-rim:%s;--ug-line-color:%s;--ug-line:%s" % (U.NAVY, f"{stroke:.2f}", U.NAVY, f"{min(2.4, max(.9, 48/size)):.2f}")
    if cname in U.RIM: st += ";--ug-rim-color:rgba(244,241,234,.85);--ug-rim:%s" % f"{stroke:.2f}"
    if frozen: st += ";--ug-blink-state:paused"
    return st + extra

def av(shape, cname, size, frozen=True, extra="", cls=""):
    return ('<svg class="%s" width="%d" height="%d" viewBox="0 0 64 64" role="img" aria-label="%s owl, %s" style="%s"><use href="#ug-%s"/></svg>'
            % (cls, size, size, U.SHAPES[shape]["label"], cname, style_for(cname, size, frozen, extra), shape))

def sprite_block(sprite_text):
    inner = re.sub(r"^<\?xml[^>]*>\s*", "", sprite_text).strip()
    inner = re.sub(r"^<svg[^>]*>", "", inner); inner = re.sub(r"</svg>\s*$", "", inner)
    return '<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0" style="position:absolute;width:0;height:0;overflow:hidden" aria-hidden="true" focusable="false">%s</svg>' % inner

def write_demo(sprite_text):
    colors = [c for c in U.COLORS]
    def grid(theme):
        head = "".join('<th><i style="background:%s"></i>%s</th>' % (h, n) for n, h in colors)
        rows = ""
        for s in U.ORDER:
            rows += '<tr><th class="rh">%s</th>%s</tr>' % (U.SHAPES[s]["label"], "".join("<td>%s</td>" % av(s, n, 48) for n, _ in colors))
        return '<table class="grid"><thead><tr><th></th>%s</tr></thead><tbody>%s</tbody></table>' % (head, rows)
    def sizes(theme):
        out = ""
        for sid, cn in (("snowy", "Tide"), ("tufts", "Abyss"), ("barn", "Coral"), ("shroom", "Sand"), ("nest", "Fog"), ("star", "Amber")):
            out += '<div class="smp"><div class="sl">%s · %s</div><div class="szs">%s</div></div>' % (
                U.SHAPES[sid]["label"], cn, "".join('<div class="sz">%s<span>%dpx</span></div>' % (av(sid, cn, z), z) for z in (16, 24, 96)))
        return out
    moods = ""
    for m, sid, cn in (("idle", "snowy", "Tide"), ("thinking", "tufts", "Lagoon"), ("working", "acorn", "Sunset"), ("needs-approval", "lantern", "Coral"), ("error", "pine", "Urchin")):
        moods += '<div class="md"><span class="ug-avatar" data-mood="%s" style="width:72px;height:72px">%s</span><span>%s</span></div>' % (m, av(sid, cn, 72, frozen=(m in ("idle",)) and True), m)
    def blink_frames():
        # frozen frames of the real idle blink: open, closing, closed, opening
        out = ""
        for lab, delay in (("open", "0s"), ("closing", "-0.645s"), ("closed", "-0.675s"), ("opening", "-0.72s")):
            out += '<div class="md">%s<span>%s</span></div>' % (av("snowy", "Tide", 96, True, ";--ug-blink-delay:%s" % delay), lab)
        return out
    css = AVATAR_CSS + '''
*{box-sizing:border-box}html,body{margin:0}
body{font-family:%s;color:#0B2239;background:#E6EDF2}
.wrap{width:1320px;padding:36px 40px 48px}
h1{font-family:%s;font-size:30px;margin:0 0 4px;font-weight:600;letter-spacing:-.3px}
.lede{margin:0 0 22px;color:#4A6378;font-size:15px}
h2{font-family:%s;font-size:18px;margin:26px 0 10px;font-weight:600}
.panel{border-radius:22px;padding:14px 18px 20px}.light{background:#F8FAFB}.dark{background:#0B2239;color:#E8EEF3}
.panel h2{margin-top:6px}
.grid{border-collapse:separate;border-spacing:7px;margin:0 auto}
.grid th,.grid td{padding:0;text-align:center;font-size:10.5px;font-weight:700}
.grid thead th{opacity:.75;width:60px}.grid thead i{display:inline-block;width:8px;height:8px;border-radius:2px;margin-right:4px;box-shadow:inset 0 0 0 1px rgba(128,128,128,.4)}
.grid .rh{text-align:right;padding-right:8px;width:60px;opacity:.85}
.grid svg{display:block;margin:0 auto}
.sizes{display:flex;flex-wrap:wrap;gap:18px 20px;padding:6px 6px 4px}
.sl{font-size:11px;font-weight:700;opacity:.7;margin-bottom:6px}.szs{display:flex;align-items:flex-end;gap:12px}
.sz{display:flex;flex-direction:column;align-items:center;gap:5px;font-size:10px;font-weight:700}.sz span,.md span:last-child{opacity:.7}
.moods{display:flex;gap:34px;align-items:flex-end;padding:8px 10px}
.md{display:flex;flex-direction:column;align-items:center;gap:8px;font-size:12px;font-weight:700}
.note{font-size:12px;color:#4A6378;margin:8px 4px 0}.dark .note{color:#9FB3C4}
''' % (FONT_B, FONT_H, FONT_H)
    html = f'''<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Uggla avatars - sprite demo</title><style>{css}</style></head><body>
{sprite_block(sprite_text)}
<div class="wrap">
<h1>Uggla avatars</h1>
<p class="lede">12 owl shapes x 12 colors from one sprite (<code>ug-&lt;shape&gt;</code> + shared <code>ug-face</code>). Sand, Amber and Fog get a navy outline; Abyss gets a light rim. Inline sprite, no build step.</p>
<div class="panel light"><h2>Light background - 48px</h2>{grid("l")}</div>
<div class="panel dark" style="margin-top:16px"><h2>Dark background - 48px</h2>{grid("d")}</div>
<h2>16 / 24 / 96px</h2>
<div class="panel light"><div class="sizes">{sizes("l")}</div></div>
<div class="panel dark" style="margin-top:12px"><div class="sizes">{sizes("d")}</div>
<p class="note">Abyss (Tufts) keeps a light rim on dark; Sand, Fog and Amber carry the navy outline on both.</p></div>
<h2>Moods (live in the browser; frozen in the PNG)</h2>
<div class="panel light"><div class="moods">{moods}</div>
<p class="note">idle blinks the eyes (scaleY) - thinking: pupils drift - working: pupils scan + bob - needs-approval: wide eyes + pulsing amber dot - error: half-lidded eyes + red dot.</p></div>
<h2>The idle blink, frame by frame (same animation, paused at four times)</h2>
<div class="panel light"><div class="moods">{blink_frames()}</div></div>
</div></body></html>'''
    (BUNDLE / "demo.html").write_text(html)

def shot_demo():
    render.shot(str(BUNDLE / "demo.html"), str(BUNDLE / "demo.png"), 1320, 2640)

if __name__ == "__main__":
    data = build_json()
    before, after = build_sprite()
    spr = (BUNDLE / "avatars-sprite.svg").read_text()
    build_individual(); build_types(data)
    (BUNDLE / "Avatar.tsx").write_text(AVATAR_TSX); (BUNDLE / "Avatar.css").write_text(AVATAR_CSS)
    shutil.copy(ROOT / "avatar.json", BUNDLE / "avatar.json")
    write_demo(spr); shot_demo()
    print("sprite", before, "->", after)
