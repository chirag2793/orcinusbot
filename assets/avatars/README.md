# Uggla avatars

12 original owl shapes x 12 colours x 5 moods. A bot stores three strings: `{ shape, color, mood }`.
Everything here is original artwork drawn for Uggla (night / Nordic-forest theme). Palette is the Uggla
logo palette: navy `#0B2239`, amber `#F5B63D`, teal `#0E9AA7`, cream `#F4F1EA`.

## Shapes
`snowy` `tufts` `barn` `pygmy` `tawny` `moon` `pine` `shroom` `nest` `acorn` `lantern` `star`
(see `avatar.json` for one-line descriptions).

## Colours
abyss `#11161C`, kelp `#2F6B3A`, coral `#FF5A5F`, sunset `#FF7A2F`, amber `#F2A91B`, sand `#E8C77E`,
lagoon `#14B8A6`, tide `#1E88E5`, deepblue `#1F3A93`, urchin `#7C4DFF`, anemone `#E84393`, fog `#9AA3AD`.

## Moods
`idle` `thinking` `working` `needs-approval` `error`

## Files
| File | What |
|---|---|
| `avatars-sprite.svg` | 12 `<symbol id="ug-<shape>">` + shared `ug-face` (eyes, pupils, beak) and `ug-disc` (facial disc). ~15 KB (3.2 KB gzip). |
| `Avatar.tsx` | React component (needs only React). Types checked with `tsc --strict`. |
| `Avatar.css` | Mood styling. Import once. |
| `avatar-types.ts` | `AvatarShape`, `AvatarColor`, `AvatarMood`, palette + shape metadata, defaults. |
| `avatar.json` | Same data for non-TS code (shapes, colours with `outline`/`rim` flags, moods, tokens). |
| `demo.html` / `demo.png` | Everything on one page (open the html in a browser to see the animations live). |

## Use
Serve `avatars-sprite.svg` as a static file (default URL `/avatars-sprite.svg`).

```tsx
import { Avatar } from "./Avatar";
import "./Avatar.css";

<Avatar shape="snowy" color="tide" size={48} mood="idle" title="Harbor" />
<Avatar shape="tufts" color="abyss" size={24} spriteUrl="/static/avatars-sprite.svg" />
```

Without React (inline the sprite once, or reference the file):

```html
<span class="ug-avatar" data-mood="working">
  <svg width="48" height="48" viewBox="0 0 64 64" style="color:#14B8A6" role="img" aria-label="Harbor">
    <use href="/avatars-sprite.svg#ug-tufts"/>   <!-- id is ug-<shape> -->
  </svg>
</span>
```
The body is `currentColor`, so `color:` on the svg tints it. Eyes, pupils, beak and facial disc keep their own colours.
Always use the whole svg viewBox `0 0 64 64`; keep `overflow: visible` (Avatar.css does) so the rim is not clipped.

## Outline and rim (readability on any background)
* Light colours (Sand, Amber, Fog) get a thin navy outline (`outline: true` in `avatar.json`).
* Abyss gets a thin cream rim so it does not vanish on a dark background (`rim: true`). The `rim` prop on `<Avatar>` forces it on/off.
* Both are done with `--ug-line` / `--ug-rim` CSS custom properties which the component sets. Stroke width is scaled with size, so it stays about 1-2 px at 16-48 px.
* The outline/rim is drawn behind the body, so internal overlaps (ears, wings) never show lines.

## Idle blink
A real eye blink: the eyes' `scaleY` goes to .05 and back (60 ms closing, 25 ms closed, 95 ms opening), at 0.60 s, 5.00 s and 5.32 s of a 9 s loop
(single blink, pause, double blink). Same timing as `uggla-logo/final/animated`. It runs in every mood except `error`.
`prefers-reduced-motion: reduce` turns all motion off. For screenshots/tests, `--ug-blink-state: paused` and `--ug-blink-delay: -0.675s` freeze the eyes closed.

## Moods: what is real and what is a stub
Eye/pupil motion is inside the sprite, driven by CSS custom properties that `Avatar.css` sets from `data-mood` (they inherit into `<use>`, also for an external sprite file; tested in Chrome):

| mood | what you get |
|---|---|
| idle | blinking |
| thinking | eyes slightly narrowed, pupils drift up and sideways (CSS keyframe `ug-glance`) |
| working | pupils scan left-right quickly, the avatar bobs 4 % |
| needs-approval | eyes wide open, pulsing amber badge dot top-right |
| error | half-lidded eyes, pupils sunk, no blinking, slightly desaturated, red badge dot |

Honest scope: the badge dots, bob and desaturation are wrapper CSS (`::after` on `.ug-avatar`), not part of the sprite, so they do not exist in the standalone `svg/` files.
Pupil motion is a simple drift/scan, not hand-keyed animation.

## Individual SVGs
`../svg/<shape>.svg` are self-contained, tintable files: set `color="..."` on the root `<svg>` (or CSS `color`) and the body follows.
They include the face, the blink animation and nothing else (no moods, no outline/rim logic).
`../svg/examples/` has each shape in its demo colour.

## Regenerate
`ugavatars.py` is the source of truth for the artwork. From the parent folder:
```
python3 build_all.py      # sprite, svgs, component, css, json, demo.html/png (needs svgo via npx, headless Chrome)
python3 build_sheets.py   # shapes-sheet.png, picker-mockup.png, sizes.png
python3 verify.py         # automated checks, prints a report
```
Adding a shape: add a function in `ugavatars.py`, put the id in `ORDER`, and re-run.
Ids in the sprite are prefixed `ug-` so it can be inlined next to other sprites.
