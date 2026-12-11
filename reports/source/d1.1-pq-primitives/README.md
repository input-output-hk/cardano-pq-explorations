# D1.1: Post-quantum primitives for Cardano

The report is written in `report.md`, with title, author, date,
and abstract in its YAML metadata. The report text is
self-contained. The published PDF is
[D1.1-cardano-pq-primitives.pdf](../../pdf/D1.1-cardano-pq-primitives.pdf).

## PDF build

Requirements: GNU Make, Pandoc 3.13 and LuaLaTeX with the standard
LaTeX packages, including `fontspec`, `unicode-math`, `titlesec` and
`fancyhdr` and `varwidth`. The template is based on Pandoc 3.13's default LaTeX
template, with IO typography and table support.

Install Barlow for IO typography. If it is unavailable, the template uses
TeX Gyre Heros and emits a LaTeX warning. Use Barlow for the published PDF.

With Pandoc and LuaLaTeX on `PATH`, use the [Makefile](Makefile) from this
directory:

```sh
make pdf
```

This creates `build/d1.1-primitives.pdf`. To build and copy it to
`reports/pdf/D1.1-cardano-pq-primitives.pdf`, run:

```sh
make export
```

Both commands rebuild when the report, template or filters change. To
force a rebuild, use `make -B pdf`. `make clean` removes build outputs
and the font cache, leaving the PDF in `reports/pdf/` intact.
The report date comes from the YAML metadata in `report.md`.

## Editing the report

Section numbers are written explicitly in the Markdown headings, so they
appear in both the source and PDF. Update them when adding or moving
sections. Pandoc automatic numbering is disabled to avoid duplicates.
The configuration enables a two-level contents list. Citations and the full
References section are ordinary Markdown in `report.md`, readable both in
Markdown viewers and in the PDF. Pandoc's citation processor is disabled;
there is no separate bibliography to maintain.

Use reference-style links with short labels: `[[FD24]]` renders as a
bracketed, linked citation, and `[[FIPS204]; [FIPS205]]` groups citations.
Locators can follow the label, for example `[[IR8547], sec. 2.1.1]`.
Use `[FD24]` when the label is part of the sentence. Add the full entry
under References and its link definition at the end of the file, for
example `[FD24]: https://eprint.iacr.org/2024/018`. Keep figures and their
source scripts in `figures/`.

The dash counts in Markdown table separator rows set relative PDF column
widths. Preserve them when editing table contents. The prototype overview
is an exception: `table-layout.lua` sets its column widths explicitly,
uses a smaller font and puts each experiment link on a separate line.
Its links use IO infrared to make them visible in the PDF.
The standardised-signature comparison table uses explicit widths on a
landscape page so all nine columns fit without overlapping.
The KES signature table reserves extra width for signing times that include
both a prepared-subtree and a subtree-building measurement.
The aggregation comparison uses a landscape page with explicit column
widths. Parenthesised thread counts stay together on one line in all tables.
These layout rules identify tables by their column headings, so caption
edits do not affect the formatting.
`pdf-links.lua` converts relative experiment links to GitHub URLs on
`main` for the PDF; Markdown links remain relative. Links to experiments
awaiting publication become available once those files are on `main`.
The `table-layout.lua` filter automatically places tables with nine or more
columns on landscape PDF pages, together with the paragraph immediately
following the table, which is treated as its explanatory note. No layout
markers are needed in the Markdown. Other output formats are unchanged.
The template uses `pdflscape` for page rotation.

`template.tex` uses Pandoc 3.13's default LaTeX template as its base, with IO
typography, an infrared title rule and section numbers, and running page
headers. See the [Pandoc manual](https://pandoc.org/MANUAL.html) for
Markdown syntax and build options.
