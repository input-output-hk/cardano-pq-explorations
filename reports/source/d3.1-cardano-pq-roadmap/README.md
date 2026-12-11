# PQ roadmap plan

This [report](output/pdf/main.pdf) outlines a phased roadmap towards a
post-quantum secure Cardano, covering technical changes and ecosystem
migration.

## Build from sources

Requires Make and TeX Live/MacTeX with `pdflatex`, BibTeX,
the `alphaurl` bibliography style (`urlbst`) and the packages listed in
[common/packages.tex](common/packages.tex).

From this directory, compile with:

```sh
make
```

The PDF is saved to [output/pdf/main.pdf](output/pdf/main.pdf).
Auxiliary build files are stored alongside it in `output/pdf/`.

Remove generated files, including the PDF, with:

```sh
make clean
```
