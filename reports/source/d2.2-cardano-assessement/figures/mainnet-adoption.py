#!/usr/bin/env python3
"""Plot the large-sample bin medians from the experiment README.

Source: mainnet-block-propagation/README.md, Large sample table, originally
cited at f0090bf721aca70349c5ee784a85ff07d7f61546. Each value is the median
across blocks of a per-block reporter quantile. Categories are equally
spaced; connecting lines guide the eye and are not a fitted model.
Uses the same SVG/TikZ approach as block-structure.py, without dependencies.
"""
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT.parents[2] / 'experiments/mainnet-block-propagation/README.md'
section = SOURCE.read_text().split('### **Large sample**')[1].split('### **Small sample**')[0]
rows = [line.split('|')[1:-1] for line in section.splitlines()
        if line.startswith('|') and line.split('|')[2].strip().isdigit()]
assert len(rows) == 8, 'Expected eight body-size bins'
labels = ['Empty', 'Up to 2 kB', '2–5 kB', '5–10 kB', '10–20 kB', '20–40 kB', '40–64 kB', '64–90 kB']
series = [('p50', [int(row[2]) for row in rows], '315B7D'),
          ('p95', [int(row[3]) for row in rows], 'B35A26')]
W, H = 800, 430
svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="800" height="430" viewBox="0 0 {W} {H}" role="img" aria-labelledby="title desc">',
       '<title id="title">Mainnet block size and adoption time</title>',
       '<desc id="desc">Median per-block p50 and p95 adoption times from slot start, by body-size category. '
       + escape('; '.join(f'{label}: p50 {row[2].strip()} ms, p95 {row[3].strip()} ms' for label, row in zip(labels, rows))) + '.</desc>',
       '<rect width="800" height="430" fill="white"/>']
tex = [r'\documentclass[border=0pt]{standalone}', r'\usepackage{fontspec}',
       r'\setsansfont{DejaVu Sans}', r'\usepackage{tikz}', r'\begin{document}',
       r'\begin{tikzpicture}[x=1pt,y=-1pt]',
       f'\\path[use as bounding box] (0,0) rectangle ({W},{H});']
for c in ['243444', 'DCE2E7', '315B7D', 'B35A26']:
    tex.append(f'\\definecolor{{c{c}}}{{HTML}}{{{c}}}')

def text(x, y, value, size=14, anchor='middle', color='243444'):
    svg.append(f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="DejaVu Sans, sans-serif" font-size="{size}" fill="#{color}">{escape(value)}</text>')
    a = {'middle': 'base', 'start': 'base west', 'end': 'base east'}[anchor]
    tex.append(f'\\node[anchor={a},inner sep=0pt,text=c{color},font={{\\sffamily\\fontsize{{{size}}}{{{size*1.2}}}\\selectfont}}] at ({x},{y}) {{{value}}};')

def line(points, color, width=1, dashed=False):
    svg.append(f'<polyline points="{" ".join(f"{x},{y}" for x,y in points)}" fill="none" stroke="#{color}" stroke-width="{width}"' + (' stroke-dasharray="7 4"' if dashed else '') + '/>')
    tex.append(f'\\draw[draw=c{color},line width={width}pt' + (',dash pattern=on 7pt off 4pt' if dashed else '') + '] ' + ' -- '.join(f'({x},{y})' for x,y in points) + ';')

text(96, 25, 'Adoption time from slot start (ms)', 16, 'start')
for value in range(0, 1001, 200):
    y = 330 - value * .26
    line([(96, y), (762, y)], 'DCE2E7')
    text(85, y + 5, f'{value} ms', anchor='end')
xs = [108 + i*92 for i in range(8)]
for x, label in zip(xs, labels):
    text(x, 355, label, 13)
text(430, 390, 'Block body size range (kB)', 16)
for name, values, color in series:
    points = [(x, 330-v*.26) for x,v in zip(xs, values)]
    line(points, color, 2.5, name == 'p95')
    for x,y in points:
        if name == 'p50':
            svg.append(f'<circle cx="{x}" cy="{y}" r="4" fill="#{color}"/>')
            tex.append(f'\\fill[c{color}] ({x},{y}) circle (4pt);')
        else:
            svg.append(f'<rect x="{x-4}" y="{y-4}" width="8" height="8" fill="#{color}"/>')
            tex.append(f'\\fill[c{color}] ({x-4},{y-4}) rectangle ({x+4},{y+4});')
    lx = 563 if name == 'p50' else 677
    line([(lx, 20), (lx+28, 20)], color, 2.5, name == 'p95')
    text(lx+36, 25, name, 15, 'start', color)
svg.append('</svg>\n')
tex.extend([r'\end{tikzpicture}', r'\end{document}', ''])
(ROOT / 'build/figures').mkdir(parents=True, exist_ok=True)
(ROOT / 'figures/mainnet-adoption.svg').write_text('\n'.join(svg))
(ROOT / 'build/figures/mainnet-adoption.tex').write_text('\n'.join(tex))
