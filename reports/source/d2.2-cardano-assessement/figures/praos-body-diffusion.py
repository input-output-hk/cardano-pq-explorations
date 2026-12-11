#!/usr/bin/env python3
"""Plot recorded Praos body-size sweeps as SVG and TikZ, without dependencies.

Each point is the median per-block p95 full-block receipt time. Lines join
measured points; no interpolation model or threshold location is inferred.
"""
import csv
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT.parents[2] / 'experiments/leios-praos-diffusion/results'
series = []
for name, filename, color in [
    ('v2', 'v2-scaled-2685-tcp.csv', '315B7D'),
    ('v3', 'v3-scaled-2685-tcp.csv', 'B35A26'),
    ('v4', 'mainnet-2685-fixed-tcp.csv', '387861'),
]:
    with (SOURCE / filename).open() as source:
        rows = [row for row in csv.DictReader(source)
                if row['label'] == 'h870' or row['label'].startswith('b')]
    values = sorted(((int(row['size_bytes']) - int(row['header_bytes'])) / 1000,
                     float(row['b_p95']) * 1000) for row in rows)
    assert [size for size, _ in values] == [0, 2, 5, 10, 20, 40, 64, 90]
    series.append((name, values, color))
W, H = 800, 430
svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="800" height="430" viewBox="0 0 {W} {H}" role="img" aria-labelledby="title desc">',
       '<title id="title">Praos block arrival by body size</title>',
       '<desc id="desc">Median per-block p95 receipt time from block generation, with an 870-byte header. '
       + escape('; '.join(name + ': ' + ', '.join(f'{size:g} kB, {delay:.0f} ms' for size, delay in values)
                           for name, values, _ in series)) + '.</desc>',
       '<rect width="800" height="430" fill="white"/>']
tex = [r'\documentclass[border=0pt]{standalone}', r'\usepackage{fontspec}',
       r'\setsansfont{DejaVu Sans}', r'\usepackage{tikz}', r'\begin{document}',
       r'\begin{tikzpicture}[x=1pt,y=-1pt]',
       f'\\path[use as bounding box] (0,0) rectangle ({W},{H});']
for c in ['243444', 'DCE2E7', '315B7D', 'B35A26', '387861']:
    tex.append(f'\\definecolor{{c{c}}}{{HTML}}{{{c}}}')

def text(x, y, value, size=14, anchor='middle', color='243444'):
    svg.append(f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="DejaVu Sans, sans-serif" font-size="{size}" fill="#{color}">{escape(value)}</text>')
    a = {'middle': 'base', 'start': 'base west', 'end': 'base east'}[anchor]
    tex.append(f'\\node[anchor={a},inner sep=0pt,text=c{color},font={{\\sffamily\\fontsize{{{size}}}{{{size*1.2}}}\\selectfont}}] at ({x},{y}) {{{value}}};')

def line(points, color, width=1, dashed=False):
    svg.append(f'<polyline points="{" ".join(f"{x},{y}" for x,y in points)}" fill="none" stroke="#{color}" stroke-width="{width}"' + (' stroke-dasharray="7 4"' if dashed else '') + '/>')
    tex.append(f'\\draw[draw=c{color},line width={width}pt' + (',dash pattern=on 7pt off 4pt' if dashed else '') + '] ' + ' -- '.join(f'({x},{y})' for x,y in points) + ';')


text(100, 25, 'Block arrival time (p95)', 16, 'start')
for value in range(0, 3501, 500):
    y = 340 - value * .08
    line([(100, y), (760, y)], 'DCE2E7')
    text(88, y + 5, f'{value:,} ms', anchor='end')
for value in range(0, 91, 10):
    x = 100 + value * 660 / 90
    text(x, 365, f'{value} kB', 12)
text(430, 405, 'Block body size', 16)
for i, (name, values, color) in enumerate(series):
    points = [(100 + size * 660 / 90, 340 - delay * .08) for size, delay in values]
    line(points, color, 2.3, name == 'v3')
    for x, y in points:
        if name == 'v2':
            svg.append(f'<circle cx="{x}" cy="{y}" r="3.5" fill="#{color}"/>')
            tex.append(f'\\fill[c{color}] ({x},{y}) circle (3.5pt);')
        elif name == 'v3':
            svg.append(f'<rect x="{x-3.5}" y="{y-3.5}" width="7" height="7" fill="#{color}"/>')
            tex.append(f'\\fill[c{color}] ({x-3.5},{y-3.5}) rectangle ({x+3.5},{y+3.5});')
        else:
            svg.append(f'<polygon points="{x},{y-4} {x-4},{y+3} {x+4},{y+3}" fill="#{color}"/>')
            tex.append(f'\\fill[c{color}] ({x},{y-4}) -- ({x-4},{y+3}) -- ({x+4},{y+3}) -- cycle;')
    lx = 520 + i * 84
    line([(lx, 20), (lx+28, 20)], color, 2.3, name == 'v3')
    text(lx+36, 25, name, 15, 'start', color)
svg.append('</svg>\n')
tex.extend([r'\end{tikzpicture}', r'\end{document}', ''])
(ROOT / 'build/figures').mkdir(parents=True, exist_ok=True)
(ROOT / 'figures/praos-body-diffusion.svg').write_text('\n'.join(svg))
(ROOT / 'build/figures/praos-body-diffusion.tex').write_text('\n'.join(tex))
