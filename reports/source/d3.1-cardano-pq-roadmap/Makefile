PDFLATEX ?= pdflatex
BIBTEX ?= bibtex
MAIN := main
OUTPUT_DIR := output/pdf
PDF := $(OUTPUT_DIR)/$(MAIN).pdf
SOURCES := $(MAIN).tex $(wildcard *.bib) $(wildcard common/*.tex) $(wildcard sections/*.tex) $(wildcard assets/*)
LATEX_FLAGS := -interaction=nonstopmode -halt-on-error -file-line-error -no-shell-escape
GENERATED_EXTENSIONS := aux bbl blg log out toc pdf synctex.gz

.DELETE_ON_ERROR:

.PHONY: all clean

all: $(PDF)

$(PDF): $(SOURCES) Makefile | $(OUTPUT_DIR)
	$(PDFLATEX) $(LATEX_FLAGS) -output-directory=$(OUTPUT_DIR) $(MAIN).tex
	$(BIBTEX) $(OUTPUT_DIR)/$(MAIN)
	$(PDFLATEX) $(LATEX_FLAGS) -output-directory=$(OUTPUT_DIR) $(MAIN).tex
	$(PDFLATEX) $(LATEX_FLAGS) -output-directory=$(OUTPUT_DIR) $(MAIN).tex

$(OUTPUT_DIR):
	mkdir -p $(OUTPUT_DIR)

clean:
	$(RM) $(addprefix $(OUTPUT_DIR)/$(MAIN).,$(GENERATED_EXTENSIONS))
