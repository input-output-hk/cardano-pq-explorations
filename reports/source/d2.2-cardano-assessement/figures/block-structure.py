#!/usr/bin/env python3
"""Generate the same conceptual diagram as SVG and TikZ (stdlib only).

This is an explanatory schematic, not a plot of measurements or an exact
serialization layout. Coordinates are shared by both output formats.
Run from the report directory; compile the generated TeX with LuaLaTeX.
"""

from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WIDTH, HEIGHT = 800, 500
# Natural size for Markdown renderers that ignore Pandoc image attributes.
DISPLAY_WIDTH = 640
INK = "243444"
BLUE = "315B7D"
GREEN = "386254"

# x, y, width, height, fill, stroke (top-left origin, in points).
BOXES = [
    (1, 1, 798, 498, "FFFFFF", "A6B2BC"),
    (20, 52, 760, 302, "F0F5F9", "A8BDCE"),
    (36, 96, 728, 52, "FFFFFF", "C3D1DC"),
    (36, 158, 728, 68, "FFFFFF", "C3D1DC"),
    (36, 236, 728, 52, "FFFFFF", "C3D1DC"),
    (20, 374, 760, 106, "F1F6F3", "B4C9BF"),
]

# x, baseline y, text, font size, bold, colour.
TEXT = [
    (21, 33, "Praos block", 23, True, INK),
    (37, 81, "Header", 21, True, BLUE),
    (52, 128, "KES signature", 18, True, BLUE),
    (290, 128, "Authenticates the header", 18, False, INK),
    (52, 187, "Operational certificate", 18, True, BLUE),
    (290, 187, "Authorizes the KES signing key", 18, False, INK),
    (290, 212, "Signed by the pool's cold key", 16, False, INK),
    (52, 268, "VRF proof", 18, True, BLUE),
    (290, 268, "Shows eligibility to produce the block", 18, False, INK),
    (52, 328, "Public keys and other header fields", 18, False, INK),
    (37, 405, "Body", 21, True, GREEN),
    (52, 437, "Transactions and their witnesses", 18, True, GREEN),
    (52, 463, "Including the public keys and signatures that authorize transactions", 17, False, INK),
]


def tex_escape(text):
    return text.replace("&", r"\&").replace("%", r"\%").replace("_", r"\_")


def main():
    svg = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{DISPLAY_WIDTH}" '
        f'height="{HEIGHT * DISPLAY_WIDTH // WIDTH}" viewBox="0 0 {WIDTH} {HEIGHT}" '
        'role="img" aria-labelledby="title description">',
        '<title id="title">Cryptographic components of a Praos block</title>',
        '<desc id="description">The header carries a KES signature '
        'authenticating the header, an operational certificate authorizing '
        'the KES key, and a VRF proof of eligibility, together with public keys and '
        'other fields. The body carries transactions and their witnesses. '
        'Schematic, not to scale.</desc>',
    ]
    tex = [
        r"\documentclass[border=0pt]{standalone}",
        r"\usepackage{fontspec}",
        r"\setsansfont{DejaVu Sans}",
        r"\usepackage{tikz}",
        r"\begin{document}",
        r"\begin{tikzpicture}[x=1pt,y=-1pt]",
        f"\\path[use as bounding box] (0,0) rectangle ({WIDTH},{HEIGHT});",
    ]
    colours = {b[4] for b in BOXES} | {b[5] for b in BOXES} | {t[5] for t in TEXT}
    for colour in sorted(colours):
        tex.insert(-2, f"\\definecolor{{c{colour}}}{{HTML}}{{{colour}}}")
    for x, y, w, h, fill, stroke in BOXES:
        svg.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" '
                   f'rx="5" fill="#{fill}" stroke="#{stroke}"/>')
        tex.append(f"\\draw[rounded corners=5pt,fill=c{fill},draw=c{stroke},"
                   f"line width=0.7pt] ({x},{y}) rectangle ({x+w},{y+h});")
    for x, y, text, size, bold, colour in TEXT:
        weight = "bold" if bold else "normal"
        svg.append(f'<text x="{x}" y="{y}" font-family="DejaVu Sans, sans-serif" '
                   f'font-size="{size}" font-weight="{weight}" '
                   f'fill="#{colour}" stroke="none">{escape(text)}</text>')
        font = rf"\sffamily\fontsize{{{size}}}{{{size * 1.2}}}\selectfont"
        if bold:
            font += r"\bfseries"
        tex.append(f"\\node[anchor=base west,inner sep=0pt,text=c{colour},"
                   f"font={{{font}}}] at ({x},{y}) {{{tex_escape(text)}}};")
    svg.append("</svg>\n")
    tex.extend([r"\end{tikzpicture}", r"\end{document}", ""])
    (ROOT / "build/figures").mkdir(parents=True, exist_ok=True)
    (ROOT / "figures/block-structure.svg").write_text("\n".join(svg))
    (ROOT / "build/figures/block-structure.tex").write_text("\n".join(tex))


if __name__ == "__main__":
    main()
