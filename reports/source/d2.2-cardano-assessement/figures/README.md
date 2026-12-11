# Report figures

## Block structure

[block-structure.py](block-structure.py) generates a conceptual diagram of
the Praos header's cryptographic components and the transaction body.
Both output formats use the same coordinates and labels. It is not a
measurement, a size comparison or an exact serialization layout.

Run `make figures` from the report directory, or use `make all` to build
the figures and document together. The generator writes:

- `figures/block-structure.svg`, retained for source Markdown previews.
- `build/figures/block-structure.tex`, compiled by LuaLaTeX into a vector
  PDF in the same directory.

Edit the Python source and regenerate; do not edit the SVG or generated
TeX by hand. Python 3, LuaLaTeX, TikZ and DejaVu Sans are the dependencies.
No additional Python packages are needed.

[figures.lua](../figures.lua) selects the PDF for LaTeX and adjusts the
relative SVG path in `build/report.md`. HTML embeds the SVG directly.
The SVG has a natural display width of 640 pixels, so source Markdown
previews also show the smaller diagram. HTML and generated Markdown use
that width explicitly; generated Markdown uses an HTML width attribute
instead of inline CSS. Change `DISPLAY_WIDTH` in the generator to adjust
browser/Markdown sizing. The Markdown figure's `width=80%` controls its
width relative to the text area in LaTeX.
Figure generation is included in the Makefile dependencies. Building HTML
or Markdown alone only generates the SVG and does not require TeX.

## Mainnet adoption times

[mainnet-adoption.py](mainnet-adoption.py) reads the large-sample table in
[the experiment README](../../../../experiments/mainnet-block-propagation/README.md)
and plots the median per-block p50 and p95 for each body-size range.
The source is cited in the report at revision
`f0090bf721aca70349c5ee784a85ff07d7f61546`. Categories are equally spaced,
and connecting lines guide the eye rather than representing a fitted model.
Axis tick labels include kB and ms units. Colours, line styles and markers
distinguish the two series.

`make figures` or `make all` generates `figures/mainnet-adoption.svg` and
`build/figures/mainnet-adoption.pdf` through the same Python/TikZ workflow
as the block diagram. No additional dependencies or network access are needed.

## Future measured plots

The remaining proposed visuals are listed beside their sections in
[report.md](../report.md).

Generate quantitative plots from the selected experiment outputs. Keep raw
data and experiment analysis in their existing directories. Each figure
script should identify its input files, source revision and aggregation.
Use consistent colours and units across the report, readable labels and
captions that state the workload, sample and measurement boundary.

Use PDF for vector plots in LaTeX and SVG or PNG for Markdown/browser
previews. When figures are added, extend the build dependencies and output
selection in the Makefile and `figures.lua`. Do not require
network access or a benchmark rerun to build the document.

## Praos body diffusion

`praos-body-diffusion.py` reads the three 2,685-node TCP sweep CSV files in
`experiments/leios-praos-diffusion/results/`. It plots median per-block p95
full-block receipt times against body size, retaining the 870-byte header.
The horizontal axis is numeric, with points at every tested size, including
an empty body. Connecting lines guide the eye rather than locating exact
TCP thresholds. Colours and marker shapes distinguish the three networks.

The report build generates `praos-body-diffusion.svg` for Markdown/HTML and
`build/figures/praos-body-diffusion.pdf` through TikZ for LaTeX/PDF.
