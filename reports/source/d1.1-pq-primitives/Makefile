PANDOC ?= pandoc
LUALATEX ?= lualatex
BUILD := build
PDF := $(BUILD)/d1.1-primitives.pdf
EXPORT_PDF := ../../pdf/D1.1-cardano-pq-primitives.pdf
SOURCES := report.md pandoc.yaml template.tex pdf-links.lua table-layout.lua Makefile $(wildcard figures/*)

.PHONY: all pdf export clean
.DELETE_ON_ERROR:

all: pdf

pdf: $(PDF)

$(BUILD)/texmf:
	mkdir -p $@

$(PDF): $(SOURCES) | $(BUILD)/texmf
	TEXMFVAR="$(abspath $(BUILD)/texmf)" TEXMFCACHE="$(abspath $(BUILD)/texmf)" \
	  $(PANDOC) --defaults pandoc.yaml --pdf-engine="$(LUALATEX)" --fail-if-warnings --output="$@"

export: $(PDF)
	mkdir -p "$(dir $(EXPORT_PDF))"
	cp "$<" "$(EXPORT_PDF)"

clean:
	rm -rf $(BUILD)
