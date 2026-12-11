PANDOC ?= pandoc
LATEXMK ?= latexmk
LUALATEX ?= lualatex
PYTHON ?= python3
BUILD := build
REPORT_DATE := $(shell date -u "+%-d %B %Y")
EXPORT_DIR := ../../pdf
EXPORT_PDF := $(EXPORT_DIR)/D2.2-cardano-pq-performance-assessment.pdf
SOURCES := report.md references.bib ieee.csl pandoc.yaml frontmatter.lua figures.lua tables.lua Makefile $(BUILD)/updated-date.txt
FIGURE_SVG := figures/block-structure.svg figures/mainnet-adoption.svg figures/praos-body-diffusion.svg
FIGURE_TEX := $(BUILD)/figures/block-structure.tex
FIGURE_PDF := $(BUILD)/figures/block-structure.pdf $(BUILD)/figures/mainnet-adoption.pdf $(BUILD)/figures/praos-body-diffusion.pdf

.PHONY: all tex pdf html markdown figures export clean FORCE
.DELETE_ON_ERROR:

all: tex pdf html markdown

tex: $(BUILD)/report.tex

pdf: $(BUILD)/report.pdf

export: $(BUILD)/report.pdf
	mkdir -p $(EXPORT_DIR)
	cp $< $(EXPORT_PDF)

html: $(BUILD)/report.html

markdown: $(BUILD)/report.md

figures: $(FIGURE_SVG) $(FIGURE_PDF)

figures/block-structure.svg $(FIGURE_TEX) &: figures/block-structure.py
	$(PYTHON) $<

figures/mainnet-adoption.svg $(BUILD)/figures/mainnet-adoption.tex &: figures/mainnet-adoption.py ../../../experiments/mainnet-block-propagation/README.md
	$(PYTHON) $<

figures/praos-body-diffusion.svg $(BUILD)/figures/praos-body-diffusion.tex &: figures/praos-body-diffusion.py ../../../experiments/leios-praos-diffusion/results/v2-scaled-2685-tcp.csv ../../../experiments/leios-praos-diffusion/results/v3-scaled-2685-tcp.csv ../../../experiments/leios-praos-diffusion/results/mainnet-2685-fixed-tcp.csv
	$(PYTHON) $<

$(BUILD)/figures/%.pdf: $(BUILD)/figures/%.tex
	$(LUALATEX) -interaction=nonstopmode -halt-on-error -output-directory=$(BUILD)/figures $<

$(BUILD):
	mkdir -p $@

FORCE:

$(BUILD)/updated-date.txt: FORCE | $(BUILD)
	@printf '%s\n' "$(REPORT_DATE)" > $@.tmp
	@if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi

$(BUILD)/report.tex: $(SOURCES) template.tex $(FIGURE_PDF) | $(BUILD)
	$(PANDOC) --defaults=pandoc.yaml --metadata updated="$(REPORT_DATE)" --to=latex --template=template.tex --fail-if-warnings --output=$@

$(BUILD)/report.pdf: $(BUILD)/report.tex $(FIGURE_PDF)
	$(LATEXMK) -lualatex -interaction=nonstopmode -halt-on-error -outdir=$(BUILD) $<

$(BUILD)/report.html: $(SOURCES) $(FIGURE_SVG) | $(BUILD)
	$(PANDOC) --defaults=pandoc.yaml --metadata updated="$(REPORT_DATE)" --to=html5 --embed-resources --fail-if-warnings --output=$@

$(BUILD)/report.md: $(SOURCES) $(FIGURE_SVG) | $(BUILD)
	$(PANDOC) --defaults=pandoc.yaml --metadata updated="$(REPORT_DATE)" --to=gfm --fail-if-warnings --output=$@

clean:
	rm -rf $(BUILD)
