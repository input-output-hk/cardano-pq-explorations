SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help
.NOTPARALLEL:

EXPERIMENT := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
NODE_DIR ?= $(EXPERIMENT)/../../../external/cardano-node
NODE_DIR := $(abspath $(NODE_DIR))
CABAL ?= cabal
PYTHON ?= python3
JOBS ?= 4
COLD_SCHEME ?= mldsa44
PROJECT := cabal.project.rotation

.PHONY: help configure build test test-unit test-network
help:
	@echo 'make test         - build, run repository test suites and the mixed-scheme devnet'
	@echo 'make build        - build node, CLI and signing helper'
	@echo 'make test-unit    - build and run component checks'
	@echo 'make test-network - build and run the twelve-node devnet scenario'
	@echo 'Override COLD_SCHEME=ed25519 for same-scheme rotation; NODE_DIR and JOBS are configurable.'

configure:
	$(PYTHON) "$(EXPERIMENT)/prepare-project.py" --node-dir "$(NODE_DIR)"

build: configure
	cd "$(NODE_DIR)" && $(CABAL) build --project-file=$(PROJECT) -j$(JOBS) \
	  cardano-node cardano-cli cold-key-rotation-tool

test: test-unit test-network

test-unit: configure
	cd "$(NODE_DIR)" && $(CABAL) test --project-file=$(PROJECT) -j$(JOBS) --test-show-details=direct \
	  cardano-ledger-conway:test:cold-key-rotation \
	  cardano-protocol:test:cold-key-rotation \
	  ouroboros-consensus:test:cold-key-rotation

test-network: build
	@cd "$(NODE_DIR)"; \
	NODE_BIN="$$($(CABAL) list-bin --project-file=$(PROJECT) exe:cardano-node)"; \
	CLI_BIN="$$($(CABAL) list-bin --project-file=$(PROJECT) cardano-cli)"; \
	TOOL_BIN="$$($(CABAL) list-bin --project-file=$(PROJECT) exe:cold-key-rotation-tool)"; \
	$(PYTHON) "$(EXPERIMENT)/network.py" --cold-scheme "$(COLD_SCHEME)" \
	  --node "$$NODE_BIN" --cli "$$CLI_BIN" --tool "$$TOOL_BIN"
