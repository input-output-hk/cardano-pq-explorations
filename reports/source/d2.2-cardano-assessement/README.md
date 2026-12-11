# Cardano PQ integration and benchmarks (D2.2)

## Scope

The report summarizes the following experiments:

- [Chain growth](../../../experiments/chain-growth/PQ-CHAIN-GROWTH-SUMMARY.md).
- [Mainnet block propagation](../../../experiments/mainnet-block-propagation/README.md).
- [Network diffusion simulations](../../../experiments/leios-praos-diffusion/README.md).
- [Post-quantum Cardano devnet](../../../experiments/pq-cardano-devnet/README.md).

## One source, several outputs

Edit `report.md`, `references.bib` and the build settings. Regenerate output
files rather than editing them. Document outputs and intermediate figure
files live in ignored `build/`. The generated SVG is retained in `figures/`
so that the source Markdown also displays the diagram.

```text
report.md + references.bib + pandoc.yaml + template.tex
                         |
                       Pandoc
                         |
                  build/report.tex
                         |
                  latexmk + LuaLaTeX
                         |
                  build/report.pdf
```

Pandoc also generates an HTML preview and Markdown with resolved citations.
The source uses Pandoc citation keys; GitHub does not resolve those keys
when displaying `report.md` directly. The HTML preview is useful before
a TeX installation is available, but does not show PDF pagination.

## Requirements and installation

For **Markdown to LaTeX**, install **Pandoc 3.13**, GNU Make 4.3 or later,
and Python 3. The diagram generator uses only Python's standard library.
Generating its vector PDF also requires LuaLaTeX, TikZ and the DejaVu Sans
font, so `make tex` now needs these figure dependencies. HTML and Markdown
builds use the SVG and do not require TeX. The maintained
`template.tex` starts from Pandoc 3.13's default template and uses its
built-in partials. Keep the executable and template versions aligned.
Review and rebuild all formats when upgrading.

Install Pandoc from its
[official release](https://github.com/jgm/pandoc/releases/tag/3.13), choosing
the package for the host architecture. For example, on Linux x86-64:

```sh
curl -fLO https://github.com/jgm/pandoc/releases/download/3.13/pandoc-3.13-linux-amd64.tar.gz
tar -xzf pandoc-3.13-linux-amd64.tar.gz
mkdir -p ~/.local/bin
install -m 755 pandoc-3.13/bin/pandoc ~/.local/bin/pandoc
```

Ensure `~/.local/bin` is on `PATH`, or pass
`PANDOC="$HOME/.local/bin/pandoc"` to Make. Download and unpack outside the
repository. Debian 12's packaged Pandoc 2.17.1.1 is older and does not
support this template; use the pinned 3.13 release.

For **LaTeX to PDF**, also install **TeX Live with LuaLaTeX** and
**latexmk**. On Debian/Ubuntu, the expected package set is:

```sh
sudo apt-get update
sudo apt-get install --no-install-recommends \
  make python3 fonts-dejavu-core latexmk texlive-luatex \
  texlive-latex-recommended texlive-latex-extra texlive-fonts-recommended \
  texlive-pictures
```

Pandoc's citation processor reads `references.bib`; this workflow does not
require a separate BibTeX or Biber invocation. See the
[Pandoc manual](https://pandoc.org/MANUAL.html) for installation dependencies,
citations and PDF generation.

## Build commands

Run from this folder:

```sh
make all       # build all four formats (also the default for plain make)
make tex       # build/report.tex, the standalone LaTeX document
make html      # build/report.html, browser preview
make markdown  # build/report.md, Markdown with rendered citations
make pdf       # generate LaTeX, then compile it with LuaLaTeX via latexmk
make export    # build PDF and copy it to reports/pdf/D2.2-cardano-pq-performance-assessment.pdf
make figures   # regenerate the block schematic as SVG and vector PDF
```

`make` defaults to `make all`. After a toolchain upgrade, use
`make -B all` to regenerate all outputs even if the sources
have not changed. `make clean` removes only this folder's
generated `build/` directory. The build fails on Pandoc warnings, including
unresolved citation keys. It does not fetch data or run experiments.

Run `make export` when updating the shareable PDF tracked in the repository.
Ordinary builds leave that copy unchanged. The front-page “Updated” date is set automatically to the current UTC date.
Building on a new date refreshes the PDF even if the source is unchanged.

The [figure guide](figures/README.md) describes the shared diagram source
and how each output format selects its image. When sharing generated
LaTeX, include `build/figures/` and compile from the report directory so
that the image paths resolve.

## Table captions, references and layout

Give each table a stable label before it and a Pandoc caption after it:

```markdown
<!-- table: tbl-header-components -->

| **Component** | **Existing size** | **PQ size considered** |
|:--|--:|:--|
| ... | ... | ... |

Table: Header components and candidate PQ sizes.
```

The build numbers captions in document order in PDF, HTML and generated
Markdown. Refer to a table with `[Table](#tbl-header-components)` to obtain
a linked, automatically numbered reference. Keep the label when editing
or moving the table; its visible wording can change freely. The source
Markdown shows the caption text but receives automatic numbers only when
built.

Column proportions in `tables.lua` are optional overrides keyed by these
labels. Other tables use Pandoc's default column layout. The build checks
for duplicate or misplaced labels, missing captions and mismatched column
counts in layout overrides.

In PDF output, tables with up to 12 body rows stay together with their
captions on one page. Longer tables retain page-breaking behaviour.
