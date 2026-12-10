#!/usr/bin/env python3
"""Uggla avatar generator: 12 owl shapes x 12 colours, one shared owl face.
Original artwork. 64x64 viewBox. Body = currentColor, facial disc / belly = cream,
eyes amber with navy pupils, small amber beak. Face + disc are defined once in the sprite."""
import json, math, os

CREAM, NAVY, AMBER, TEAL = "#F4F1EA", "#0B2239", "#F5B63D", "#0E9AA7"

COLORS = [
    ("Abyss", "#11161C"), ("Kelp", "#2F6B3A"), ("Coral", "#FF5A5F"), ("Sunset", "#FF7A2F"),
    ("Amber", "#F2A91B"), ("Sand", "#E8C77E"), ("Lagoon", "#14B8A6"), ("Tide", "#1E88E5"),
    ("Deep Blue", "#1F3A93"), ("Urchin", "#7C4DFF"), ("Anemone", "#E84393"), ("Fog", "#9AA3AD"),
]
LIGHT = {"Sand", "Amber", "Fog"}          # get navy outline (rim + disc line)
RIM = {"Abyss"}                           # gets a light rim so it never vanishes on dark backgrounds

def f(v): return ("%.2f" % v).rstrip("0").rstrip(".") if v != int(v) else str(int(v))
def P(*v): return " ".join(f(x) for x in v)
def circ(cx, cy, r): return '<circle cx="%s" cy="%s" r="%s"/>' % (f(cx), f(cy), f(r))
def path(d): return '<path d="%s"/>' % d
def ell(cx, cy, rx, ry): return '<ellipse cx="%s" cy="%s" rx="%s" ry="%s"/>' % (f(cx), f(cy), f(rx), f(ry))
def rect(x, y, w, h, r=0): return '<rect x="%s" y="%s" width="%s" height="%s"%s/>' % (f(x), f(y), f(w), f(h), (' rx="%s"' % f(r)) if r else "")

def rpoly(pts, r):
    """closed polygon with rounded corners -> path d"""
    n = len(pts); out = []
    for i in range(n):
        p0, p1, p2 = pts[i - 1], pts[i], pts[(i + 1) % n]
        rr = r[i] if isinstance(r, list) else r
        def toward(a, b, d):
            dx, dy = b[0] - a[0], b[1] - a[1]; L = math.hypot(dx, dy); d = min(d, L / 2)
            return (a[0] + dx / L * d, a[1] + dy / L * d)
        out.append((toward(p1, p0, rr), p1, toward(p1, p2, rr)))
    d = "M" + P(*out[0][0])
    for i, (a, c, b) in enumerate(out):
        if i: d += "L" + P(*a)
        d += "Q" + P(*c, *b)
    return d + "Z"


def crescent(c1, R1, c2, R2):
    """path for circle1 minus circle2 (arcs, exact)"""
    (x1, y1), (x2, y2) = c1, c2
    d = math.hypot(x2 - x1, y2 - y1)
    a = (R1 * R1 - R2 * R2 + d * d) / (2 * d); h = math.sqrt(R1 * R1 - a * a)
    mx, my = x1 + a * (x2 - x1) / d, y1 + a * (y2 - y1) / d
    A = (mx + h * (y2 - y1) / d, my - h * (x2 - x1) / d)
    B = (mx - h * (y2 - y1) / d, my + h * (x2 - x1) / d)
    def arc(c, R, P, Q, want_inside_of, inside):
        aP = math.atan2(P[1] - c[1], P[0] - c[0]); aQ = math.atan2(Q[1] - c[1], Q[0] - c[0])
        span = (aQ - aP) % (2 * math.pi)
        mid = aP + span / 2; m = (c[0] + R * math.cos(mid), c[1] + R * math.sin(mid))
        ins = math.hypot(m[0] - want_inside_of[0][0], m[1] - want_inside_of[0][1]) < want_inside_of[1]
        if ins == inside: sweep, sp = 1, span
        else: sweep, sp = 0, 2 * math.pi - span
        return "A%s %s 0 %d %d %s %s" % (f(R), f(R), 1 if sp > math.pi else 0, sweep, f(Q[0]), f(Q[1]))
    d_ = "M" + P(*A) + arc(c1, R1, A, B, (c2, R2), False) + arc(c2, R2, B, A, (c1, R1), True) + "Z"
    return d_

def star_pts(cx, cy, R, r, n=5, rot=-90):
    pts = []
    for i in range(n * 2):
        a = math.radians(rot + i * 180 / n); rad = R if i % 2 == 0 else r
        pts.append((cx + rad * math.cos(a), cy + rad * math.sin(a)))
    return pts

# ---- details painted over the body (always clipped to the body silhouette)
def shade(op=.22): return 'fill="%s" fill-opacity="%s"' % (NAVY, op)
def lines(ds, w=1.3, col=NAVY, op=.25):
    return '<path fill="none" stroke="%s" stroke-opacity="%s" stroke-width="%s" stroke-linecap="round" d="%s"/>' % (col, op, f(w), ds)

# ---- shared face geometry (scale 1): eye centres (+-EX, 0), disc = two overlapping circles
EX, ER, PR = 7.6, 6.6, 3.2
DR, DD = 12.5, 7.0
DH = math.sqrt(DR * DR - DD * DD)
DISC_D = "M0 %s A%s %s 0 1 1 0 %s A%s %s 0 1 1 0 %sZ" % (f(-DH), f(DR), f(DR), f(DH), f(DR), f(DR), f(-DH))
# disc outline path is centred on (0,0); circles are at x=+-DD, so shift
def disc_path():
    # right circle centre (DD,0): from top intersection (0,-DH) round the right to (0,DH);
    # left circle centre (-DD,0): from (0,DH) round the left back to (0,-DH).
    return "M0 %sA%s %s 0 1 1 0 %sA%s %s 0 1 1 0 %sZ" % (f(-DH), f(DR), f(DR), f(DH), f(DR), f(DR), f(-DH))

def build_shapes():
    S = {}
    # 1 Snowy: plump round snowy owl, no tufts, speckled
    S["snowy"] = dict(
        label="Snowy", desc="plump round snowy owl: no tufts, speckled chest",
        body=[circ(32, 33, 28)], face=(32, 31, 1.0),
        extras=[ '<path fill="%s" d="M-4 49C14 44 24 42 32 42C40 42 50 44 68 49L68 70L-4 70Z"/>' % CREAM,
                 lines("M18 12H23M28 8H34M41 12H46M10 24H14M50 24H54", 1.6, NAVY, .22),
                 lines("M20 50H24M30 52H35M40 50H44M25 57H29M36 58H40", 1.4, NAVY, .22)])
    # 2 Tufts: long-eared owl: tall, long narrow ear tufts
    S["tufts"] = dict(
        label="Tufts", desc="long-eared owl: tall body, long upright ear tufts",
        body=[path("M13 32C10 24 9 12 10 1C16 6 21 10 25 13C28 12 36 12 39 13C43 10 48 6 54 1C55 12 54 24 51 32C51 47 44 61 32 61C20 61 13 47 13 32Z")],
        face=(32, 33, .9),
        extras=[lines("M13 11L19 14M12 17L19 19M51 11L45 14M52 17L45 19", 1.3, NAVY, .3),
                '<path fill="%s" d="M-4 52C14 48 24 47 32 47C40 47 50 48 68 52L68 70L-4 70Z"/>' % CREAM,
                lines("M22 54L24 58M30 53V59M38 54L40 58", 1.4, NAVY, .25)])
    # 3 Barn: heart-shaped body and heart disc
    heart = "M32 59C13 47 4 37 4 25C4 14 12 8 20 8C26 8 30 11 32 15C34 11 38 8 44 8C52 8 60 14 60 25C60 37 51 47 32 59Z"
    S["barn"] = dict(
        label="Barn", desc="barn owl: heart-shaped body with a heart-shaped facial disc",
        body=[path(heart)], face=(32, 28, 1.0), disc=dict(
            d="M32 56C17 46 9.5 37 9.5 26C9.5 17.5 15 12.5 21 12.5C26 12.5 30 15.5 32 19.5C34 15.5 38 12.5 43 12.5C49 12.5 54.5 17.5 54.5 26C54.5 37 47 46 32 56Z"),
        extras=[lines("M16 55L18 50M46 55L44 50", 1.2, NAVY, .0)])
    # 4 Pygmy: tiny standing owl, big head over a small body with feet
    S["pygmy"] = dict(
        label="Pygmy", desc="tiny owl standing: big round head on a small body with feet",
        body=[circ(32, 25, 22), ell(32, 48, 15, 11), circ(24, 59, 4), circ(40, 59, 4)],
        face=(32, 26, .95),
        extras=[ell(32, 51, 9, 7).replace("<ellipse", '<ellipse fill="%s"' % CREAM),
                lines("M28 49V53M32 48V54M36 49V53", 1.2, NAVY, .25)])
    # 5 Tawny: bell-shaped full-body owl with streaked chest and folded wings
    S["tawny"] = dict(
        label="Tawny", desc="tawny owl: round head flowing into folded wings and a streaked chest",
        body=[path("M32 3C46 3 56 12 56 25C56 31 58 36 59 43C60 53 55 61 46 61C40 61 36 59 32 59C28 59 24 61 18 61C9 61 4 53 5 43C6 36 8 31 8 25C8 12 18 3 32 3Z")],
        face=(32, 24, .98),
        extras=[ell(32, 49, 12, 13).replace("<ellipse", '<ellipse fill="%s"' % CREAM),
                lines("M26 43L28 48M32 42V49M38 43L36 48M27 53L28.5 57M32 53V58M37 53L35.5 57", 1.5, NAVY, .35),
                lines("M10 38C12 48 14 54 19 58M54 38C52 48 50 54 45 58", 1.4, NAVY, .28)])
    # 6 Moon: round owl with a crescent moon curling behind it
    S["moon"] = dict(
        label="Moon", desc="moon-phase owl: a round body with a crescent bite taken out of the sky side",
        body=[path(crescent((32, 34), 28, (50, 15), 19))], face=(28, 38, .92), extras=[])
    # 7 Pine: three-tier fir tree owl
    pine = rpoly([(32, 2), (44, 19), (38, 19), (51, 36), (44, 36), (61, 60), (3, 60), (20, 36), (13, 36), (26, 19), (20, 19)],
                 [3, 2.5, 2, 2.5, 2, 4, 4, 2, 2.5, 2, 2.5])
    S["pine"] = dict(
        label="Pine", desc="fir-tree owl: three feathery tiers, face on the lowest",
        body=[path(pine)], face=(32, 47, .8),
        extras=[lines("M31 11L32 15M29 30L32 34M20 50L25 53M44 50L39 53", 1.2, NAVY, .0)])
    # 8 Wings: wings spread wide, scalloped feather tips
    S["shroom"] = dict(
        label="Shroom", desc="forest toadstool owl: spotted cap for a head, short stem for a body",
        body=[path("M3 37C3 18 16 5 32 5C48 5 61 18 61 37C61 40 59 42 56 42H8C5 42 3 40 3 37Z"),
              path("M21 40C22 49 21 55 17 59.5C16.5 61 17.5 62 19 62H45C46.5 62 47.5 61 47 59.5C43 55 42 49 43 40Z")],
        face=(32, 26, .92),
        extras=['<path %s d="M-2 36H70V44H-2Z"/>' % shade(.24)] +
               ['<circle fill="%s" fill-opacity=".92" cx="%s" cy="%s" r="%s"/>' % (CREAM, x, y, r) for x, y, r in ((13, 17, 4), (51, 14, 3.4), (7, 31, 2.8), (57, 31, 3), (32, 9, 2.6))] +
               [lines("M28 47V57M36 47V57", 1.3, NAVY, .22)])
    # 9 Nest: owl head resting in a woven nest
    S["nest"] = dict(
        label="Nest", desc="owl head in a woven twig nest",
        body=[circ(32, 24, 21), path("M3 38C3 36 5 35 8 35.5C16 37 24 37.5 32 37.5C40 37.5 48 37 56 35.5C59 35 61 36 61 38C61 51 48 61 32 61C16 61 3 51 3 38Z"),
              path("M-1 31L14 37.5L12.5 40.5L-2.5 34ZM65 31L50 37.5L51.5 40.5L66.5 34Z")],
        face=(32, 24, .93), extras=['NEST'])
    # 10 Acorn
    S["acorn"] = dict(
        label="Acorn", desc="acorn owl: scaly cap with a stem over a round nut body",
        body=[path("M10 30C10 48 20 60 32 63C44 60 54 48 54 30Z"),
              path("M5 31C5 17 17 10 32 10C47 10 59 17 59 31C59 34 57 35 54 35H10C7 35 5 34 5 31Z"),
              path("M30 10L28 3C28 1.5 29.5 1 31 1.2C33 1.5 35.5 3 35.5 5.5L34 10Z")],
        face=(32, 41, .9), extras=['ACORN'])
    # 11 Lantern
    S["lantern"] = dict(
        label="Lantern", desc="hanging lantern with an owl glowing inside the glass",
        body=[path("M10 20C10 17 12 16 15 16H49C52 16 54 17 54 20V48C54 51 52 52 49 52H15C12 52 10 51 10 48Z"),
              path("M7 20L19 9H45L57 20Z"),
              path("M8 51H56C58 51 59 53 59 55C59 58 57 59 55 59H9C7 59 5 58 5 55C5 53 6 51 8 51Z"),
              path("M26 9C26 3 29 1 32 1C35 1 38 3 38 9H34.5C34.5 6 33.5 5 32 5C30.5 5 29.5 6 29.5 9Z")],
        face=(32, 35, .92), extras=[lines("M10.5 19V51M53.5 19V51", 1.3, NAVY, .35)])
    # 12 Star
    S["star"] = dict(
        label="Star", desc="chubby five-point night star with the owl face in the middle",
        body=[path(rpoly(star_pts(32, 35, 31, 20.5), 5))], face=(32, 37, .76), extras=[])
    return S

SHAPES = build_shapes()
ORDER = ["snowy", "tufts", "barn", "pygmy", "tawny", "moon", "pine", "shroom", "nest", "acorn", "lantern", "star"]
CMAP = dict(COLORS)
DEMO = dict(zip(ORDER, ["Tide", "Abyss", "Coral", "Lagoon", "Urchin", "Fog", "Sunset", "Sand", "Deep Blue", "Kelp", "Anemone", "Amber"]))

# ---------------------------------------------------------------- sprite pieces
CYCLE = 9.0; CLOSED = .05
def blink_keyframes():
    ev = [(0.60, 60, 25, 95), (5.00, 60, 25, 95), (5.32, 60, 25, 95)]
    kf = [(0.0, 1, None)]
    for st, c, h, o in ev:
        t1 = st + c / 1000; t2 = t1 + h / 1000; t3 = t2 + o / 1000
        kf += [(st, 1, "ease-in"), (t1, CLOSED, None), (t2, CLOSED, "ease-out"), (t3, 1, None)]
    kf.append((CYCLE, 1, None))
    out = []
    for t, sy, ease in kf:
        e = ";animation-timing-function:%s" % ease if ease else ""
        out.append("%s%%{transform:scaleY(%s)%s}" % (f(round(100.0 * t / CYCLE, 2)), f(sy), e))
    return "@keyframes ug-blink{" + "".join(out) + "}"

SPRITE_CSS = (
    ".ug-lid{transform-box:fill-box;transform-origin:center;animation:ug-blink 9s linear infinite;"
    "animation-play-state:var(--ug-blink-state,running);animation-delay:var(--ug-blink-delay,0s)}"
    ".ug-ball{transform-box:fill-box;transform-origin:center;transform:scale(var(--ug-ex,1),var(--ug-ey,1))}"
    ".ug-pupil{animation-name:var(--ug-look,none);animation-duration:var(--ug-look-dur,3.2s);animation-iteration-count:infinite;animation-timing-function:ease-in-out;animation-play-state:var(--ug-blink-state,running);animation-delay:var(--ug-look-delay,0s);"
    "transform:translate(var(--ug-px,0px),var(--ug-py,0px))}"
    + blink_keyframes() +
    "@keyframes ug-glance{0%,100%{transform:translate(-1.4px,-1.3px)}45%,55%{transform:translate(1.4px,-1.5px)}}"
    "@keyframes ug-scan{0%,100%{transform:translate(-1.6px,.4px)}50%{transform:translate(1.6px,.4px)}}"
    "@media (prefers-reduced-motion:reduce){.ug-lid,.ug-pupil{animation:none}}")

def face_inner():
    """eyes + beak, centred on (0,0). Defined once in the sprite as #ug-face."""
    out = ""
    for sgn in (-1, 1):
        out += ('<g class="ug-lid"><g class="ug-ball"><circle cx="%s" r="%s" fill="%s"/>'
                '<circle class="ug-pupil" cx="%s" cy=".9" r="%s" fill="%s"/></g></g>') % (
            f(sgn * EX), f(ER), AMBER, f(sgn * EX - sgn * .9), f(PR), NAVY)
    out += '<path d="M-2.5 5.4H2.5L0 10.4Z" fill="%s" stroke="%s" stroke-width="1.2" stroke-linejoin="round"/>' % (AMBER, AMBER)
    return out

def disc_el(d, extra=""):
    return ('<path fill="%s" stroke="var(--ug-line-color,none)" stroke-width="var(--ug-line,0)" stroke-linejoin="round" d="%s"%s/>' % (CREAM, d, extra))

def body_group(sid):
    S = SHAPES[sid]; els = []
    for e in S["body"]:
        els.append(e)
    return els

def moon_parts():
    # crescent hugging the upper-right of the head, separated from it by a thin gap (mask)
    return dict(
        mask='<mask id="ug-moon-m" maskUnits="userSpaceOnUse" x="-10" y="-10" width="84" height="84"><rect x="-10" y="-10" width="84" height="84" fill="#fff"/>%s</mask>' % '<circle cx="29" cy="37" r="26" fill="#000"/>',
        cres='<g mask="url(#ug-moon-m)"><circle cx="40" cy="25" r="27"/></g>')

def symbol(sid):
    S = SHAPES[sid]; uid = "ug-" + sid
    body_svg = "".join(S["body"])
    defs = '<g id="%s-b">%s</g>' % (uid, body_svg)
    out = '<use href="#%s-b" fill="currentColor" stroke="var(--ug-rim-color,none)" stroke-width="var(--ug-rim,0)" stroke-linejoin="round"/>' % uid
    out += '<use href="#%s-b" fill="currentColor"/>' % uid
    # extras (clipped)
    ex = S.get("extras", [])
    ex_svg = ""
    for e in ex:
        if e == "NEST":
            ex_svg += nest_extras()
        elif e == "ACORN":
            ex_svg += acorn_extras()
        else:
            ex_svg += e
    if ex_svg:
        defs += '<clipPath id="%s-c">%s</clipPath>' % (uid, body_svg)
        out += '<g clip-path="url(#%s-c)">%s</g>' % (uid, ex_svg)
    # face
    cx, cy, s = S["face"]
    tf = "translate(%s %s)%s" % (f(cx), f(cy), (" scale(%s)" % f(s)) if s != 1 else "")
    if S.get("disc"):
        d = disc_el(S["disc"]["d"])
        out += d + '<g transform="%s"><use href="#ug-face"/></g>' % tf
    else:
        out += '<g transform="%s"><use href="#ug-disc"/><use href="#ug-face"/></g>' % tf
    return '<symbol id="%s" viewBox="0 0 64 64" overflow="visible"><defs>%s</defs>%s</symbol>' % (uid, defs, out)

def nest_extras():
    # darker woven bowl + straw lines
    bowl = "M3 38C3 36 5 35 8 35.5C16 37 24 37.5 32 37.5C40 37.5 48 37 56 35.5C59 35 61 36 61 38C61 51 48 61 32 61C16 61 3 51 3 38Z"
    s = '<path %s d="%s"/>' % (shade(.28), bowl)
    s += lines("M7 41C20 46 44 46 57 41M8 47C20 52 44 52 56 47M14 53C24 57 40 57 50 53", 1.5, CREAM, .5)
    s += lines("M14 38L11 58M24 40L22 61M34 41V61M44 40L46 61M54 38L58 56", 1.4, CREAM, .35)
    s += lines("M4 37C18 40 46 40 60 37", 2.2, CREAM, .55)
    return s

def acorn_extras():
    cap = "M5 31C5 17 17 10 32 10C47 10 59 17 59 31C59 34 57 35 54 35H10C7 35 5 34 5 31Z"
    s = '<path %s d="%s"/>' % (shade(.3), cap)
    d = ""
    for y, off in ((17, 0), (23, 3.5), (29, 0)):          # overlapping scale rows, one path
        for x in range(8 + int(off), 60, 7):
            d += "M%s %sq3.5 3.5 7 0" % (f(x - 3.5), y)
    s += '<path fill="none" stroke="%s" stroke-opacity=".4" stroke-width="1.3" stroke-linecap="round" d="%s"/>' % (CREAM, d)
    return s

def sprite_inner():
    face = '<symbol id="ug-face" overflow="visible">%s</symbol>' % face_inner()
    disc = '<symbol id="ug-disc" overflow="visible">%s</symbol>' % disc_el(disc_path(), "")
    return face + disc + "".join(symbol(s) for s in ORDER)

def sprite():
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><title>Uggla avatars</title>'
            '<style>%s</style>%s</svg>' % (SPRITE_CSS, sprite_inner()))

if __name__ == "__main__":
    open("/tmp/ug-sprite-raw.svg", "w").write(sprite()); print(len(sprite()))
