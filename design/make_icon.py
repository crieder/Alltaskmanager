"""Alltaskmanager: App-Symbol „Krake“.

Erzeugt aus einer Geometrie SVG, PNG (16–256 px) und ICO in design/icon/.
Ab 24 px abwärts gilt die vereinfachte Fassung (drei Arme, größere Augen, keine Fenster).
Aufruf: python design/make_icon.py
"""
import os
from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "icon")
TIEFSEE, KORALLE, SAND, CYAN, PUPILLE = "#0f3640", "#ff7a59", "#ffd8a8", "#8ce0e8", "#3b1f1a"
SIZES = (16, 24, 32, 48, 64, 128, 256)


def shapes(small):
    """Liste der Formen im 128er Raster, von hinten nach vorn."""
    sw = 12 if small else 9
    arms = [((46, 66), (40, 84), (30, 88), (22, 98)), ((58, 70), (56, 88), (54, 96), (50, 108)),
            ((70, 70), (72, 88), (74, 96), (78, 108)), ((82, 66), (88, 84), (98, 88), (106, 98))]
    if small:
        arms = [arms[0], ((64, 70), (64, 82), (64, 94), (64, 106)), arms[3]]
    s = [("rrect", (0, 0, 128, 128, 28), TIEFSEE)]
    s += [("curve", (a, sw), KORALLE) for a in arms]
    s.append(("ellipse", (64, 50, 36, 30) if small else (64, 50, 32, 28), KORALLE))
    if not small:
        for x, y, col in ((14, 90, SAND), (98, 90, CYAN)):
            s += [("rrect", (x, y, 18, 14, 3), col), ("rrect", (x, y, 18, 4, 2), "#0f364059")]
    r, p = (10, 6) if small else (8, 4)
    for x in (52, 76):
        s += [("ellipse", (x, 50, r, r), "#ffffff"), ("ellipse", (x + 2, 51, p, p), PUPILLE)]
    return s


def to_svg(small, px=None):
    size = f' width="{px}" height="{px}"' if px else ""
    body = []
    for kind, g, col in shapes(small):
        fill = col[:7]
        op = f' fill-opacity="{int(col[7:], 16) / 255:.2f}"' if len(col) > 7 else ""
        if kind == "rrect":
            x, y, w, h, r = g
            body.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}"{op}/>')
        elif kind == "ellipse":
            cx, cy, rx, ry = g
            body.append(f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="{fill}"/>')
        else:
            (p0, p1, p2, p3), sw = g
            d = f"M{p0[0]} {p0[1]}C{p1[0]} {p1[1]} {p2[0]} {p2[1]} {p3[0]} {p3[1]}"
            body.append(f'<path d="{d}" fill="none" stroke="{fill}" stroke-width="{sw}" stroke-linecap="round"/>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"{size} role="img" aria-label="Alltaskmanager">'
            + "".join(body) + "</svg>\n")


def rgba(col):
    a = int(col[7:], 16) if len(col) > 7 else 255
    return tuple(int(col[i:i + 2], 16) for i in (1, 3, 5)) + (a,)


def to_png(px):
    small = px <= 24
    ss = 8
    f = px * ss / 128
    im = Image.new("RGBA", (px * ss, px * ss), (0, 0, 0, 0))
    for kind, g, col in shapes(small):
        layer = Image.new("RGBA", im.size, (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        c = rgba(col)
        if kind == "rrect":
            x, y, w, h, r = g
            d.rounded_rectangle([x * f, y * f, (x + w) * f - 1, (y + h) * f - 1], radius=r * f, fill=c)
        elif kind == "ellipse":
            cx, cy, rx, ry = g
            d.ellipse([(cx - rx) * f, (cy - ry) * f, (cx + rx) * f, (cy + ry) * f], fill=c)
        else:
            (p0, p1, p2, p3), sw = g
            rad = sw * f / 2
            for i in range(121):
                t = i / 120
                x = (1 - t) ** 3 * p0[0] + 3 * (1 - t) ** 2 * t * p1[0] + 3 * (1 - t) * t ** 2 * p2[0] + t ** 3 * p3[0]
                y = (1 - t) ** 3 * p0[1] + 3 * (1 - t) ** 2 * t * p1[1] + 3 * (1 - t) * t ** 2 * p2[1] + t ** 3 * p3[1]
                d.ellipse([x * f - rad, y * f - rad, x * f + rad, y * f + rad], fill=c)
        im.alpha_composite(layer)
    return im.resize((px, px), Image.LANCZOS)


def main():
    os.makedirs(OUT, exist_ok=True)
    w = lambda name, text: open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n").write(text)
    w("alltaskmanager.svg", to_svg(False))
    w("alltaskmanager-klein.svg", to_svg(True))
    pngs = {px: to_png(px) for px in SIZES}
    for px, im in pngs.items():
        im.save(os.path.join(OUT, f"alltaskmanager-{px}.png"), optimize=True)
    pngs[256].save(os.path.join(OUT, "alltaskmanager.ico"), sizes=[(p, p) for p in SIZES],
                   append_images=[pngs[p] for p in SIZES if p != 256])
    print("ok", OUT)


if __name__ == "__main__":
    main()
