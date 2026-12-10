SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help
ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
PYTHON ?= python3
CONFIG ?= $(ROOT)/experiments.json
BUILD_ROOT ?= $(ROOT)/builds
NODE_DIR ?= $(ROOT)/../../external/cardano-node
RUN_ROOT ?= $(ROOT)/runs/$(shell date -u +%Y%m%d-%H%M%S)
RESULTS ?= $(ROOT)/results/current
RUNS ?= A A1 B C D E
JOBS ?= 6
BLOCKS ?= 100

.PHONY: help build experiments summarise
help:
	@echo 'make build       - build the four binary variants for the six experiments'
	@echo 'make experiments - run the selected experiments sequentially (requires builds and sudo)'
	@echo 'make summarise   - summarise a complete six-run results directory'
	@echo 'Override RUNS="A B", CONFIG, NODE_DIR, BUILD_ROOT, RUN_ROOT, RESULTS or JOBS as needed.'
	@echo 'BLOCKS=100 selects measured blocks per run; for example: make experiments BLOCKS=50 RESULTS=results/50-blocks'
	@echo 'Use a new RESULTS directory when rerunning; existing results are never overwritten.'

build:
	$(PYTHON) "$(ROOT)/scripts/experiments.py" build --config "$(CONFIG)" --node-dir "$(NODE_DIR)" --build-root "$(BUILD_ROOT)" --runs $(RUNS) --jobs $(JOBS)

experiments:
	$(PYTHON) "$(ROOT)/scripts/experiments.py" run --config "$(CONFIG)" --node-dir "$(NODE_DIR)" --build-root "$(BUILD_ROOT)" --run-root "$(RUN_ROOT)" --results "$(RESULTS)" --runs $(RUNS) --blocks $(BLOCKS)

summarise:
	$(PYTHON) "$(ROOT)/scripts/summarise.py" "$(RESULTS)"
