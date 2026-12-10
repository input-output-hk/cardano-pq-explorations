SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help
.NOTPARALLEL:

DEVNET_DIR := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
REPO_DIR := $(abspath $(DEVNET_DIR)/../../..)
NODE_DIR ?= $(REPO_DIR)/external/cardano-node
PROJECT_FILE ?= $(NODE_DIR)/cabal.project
override PROJECT_FILE := $(abspath $(PROJECT_FILE))
BUILD_DIR ?= $(NODE_DIR)/dist-newstyle
override BUILD_DIR := $(abspath $(BUILD_DIR))
CABAL ?= cabal
CABAL_ARGS ?=
PYTHON ?= python3
TX_COUNT ?= 10
TX_TIMEOUT ?= 300

WORKING_DIR ?= $(DEVNET_DIR)/run-manual
override WORKING_DIR := $(abspath $(WORKING_DIR))
TC ?= 1
RATE ?= 50mbit
DELAY ?= 50ms
MAX_BH_SIZE ?= 9000
NS_PREFIX ?= pq-devnet
BRIDGE ?= br-pq
export WORKING_DIR TC RATE DELAY MAX_BH_SIZE NS_PREFIX BRIDGE

.PHONY: help configure build run stop status analyse clean transactions

help:
	@echo 'make build   - build the node and CLI (PQ defaults if unconfigured)'
	@echo 'make run     - build and launch a fresh twelve-node devnet'
	@echo 'make transactions - submit TX_COUNT payments and check inclusion on all nodes'
	@echo 'make status  - show node processes and latest logged tips'
	@echo 'make stop    - stop nodes and remove network namespaces'
	@echo 'make analyse - summarise saved logs and write analysis.json'
	@echo 'make clean   - delete the stopped run, including logs, keys and databases'
	@echo 'With defaults: run for about 15-20 minutes; check advancing tips with make status.'
	@echo 'Analysis skips 60 slots after the first block; check the remaining sample size.'
	@echo 'Run make stop, then make analyse; recorded shutdown bearer errors are reported separately.'
	@echo 'Override WORKING_DIR, TC, RATE or DELAY as needed; keep the same settings for stop.'

configure:
	@test -f "$(PROJECT_FILE)" || { echo "Missing Cabal project: $(PROJECT_FILE)" >&2; exit 1; }
	@if [ ! -f "$(PROJECT_FILE).local" ]; then \
	  cat "$(DEVNET_DIR)/../variants/common.project.local" \
	      "$(DEVNET_DIR)/../variants/C-pq-signatures.project.local" > "$(PROJECT_FILE).local"; \
	fi

build: configure
	cd "$(NODE_DIR)" && $(CABAL) build --project-dir="$(dir $(PROJECT_FILE))" \
	  --project-file="$(notdir $(PROJECT_FILE))" --builddir="$(BUILD_DIR)" \
	  $(CABAL_ARGS) cardano-node cardano-cli

run: build
	@test ! -e "$(WORKING_DIR)" || { echo 'WORKING_DIR already exists; choose a new directory to preserve existing data.' >&2; exit 1; }
	@if [ "$(TC)" = 1 ]; then \
	  namespaces=$$(sudo ip netns list); \
	  if printf '%s\n' "$$namespaces" | grep -Fq '$(NS_PREFIX):'; then \
	    echo 'Devnet namespaces already exist; stop the existing run first.' >&2; exit 1; \
	  fi; \
	fi
	@cd "$(NODE_DIR)"; \
	CARDANO_NODE="$$($(CABAL) list-bin --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" --builddir="$(BUILD_DIR)" $(CABAL_ARGS) cardano-node)"; \
	CARDANO_CLI="$$($(CABAL) list-bin --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" --builddir="$(BUILD_DIR)" $(CABAL_ARGS) cardano-cli)"; \
	test -x "$$CARDANO_NODE" && test -x "$$CARDANO_CLI"; \
	export CARDANO_NODE CARDANO_CLI; \
	bash "$(DEVNET_DIR)/run.sh" up

transactions:
	@cd "$(NODE_DIR)"; \
	CARDANO_CLI="$$($(CABAL) list-bin --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" --builddir="$(BUILD_DIR)" $(CABAL_ARGS) cardano-cli)"; \
	test -x "$$CARDANO_CLI"; \
	$(PYTHON) "$(DEVNET_DIR)/scripts/submit-transactions.py" "$(WORKING_DIR)" \
	  --cli "$$CARDANO_CLI" --count "$(TX_COUNT)" --timeout "$(TX_TIMEOUT)"

stop:
	bash "$(DEVNET_DIR)/run.sh" down

status:
	bash "$(DEVNET_DIR)/run.sh" status

analyse:
	$(PYTHON) "$(DEVNET_DIR)/scripts/analyse.py" "$(WORKING_DIR)" --json "$(WORKING_DIR)/analysis.json"

clean:
	@if [ ! -e "$(WORKING_DIR)" ]; then echo 'No run directory to clean.'; exit 0; fi; \
	test ! -L "$(WORKING_DIR)" && test -f "$(WORKING_DIR)/run.json" && test -d "$(WORKING_DIR)/genesis" || \
	  { echo 'Refusing to delete a directory without devnet run.json and genesis, or a symbolic link.' >&2; exit 1; }; \
	for pidfile in "$(WORKING_DIR)"/*/node.pid; do \
	  [ -f "$$pidfile" ] || continue; \
	  pid=$$(cat "$$pidfile"); \
	  if kill -0 "$$pid" 2>/dev/null; then echo 'Nodes are still running; use make stop first.' >&2; exit 1; fi; \
	done; \
	if [ "$(TC)" = 1 ]; then \
	  namespaces=$$(sudo ip netns list); \
	  if printf '%s\n' "$$namespaces" | grep -Fq '$(NS_PREFIX):'; then \
	    echo 'Devnet namespaces still exist; use make stop first.' >&2; exit 1; \
	  fi; \
	fi; \
	rm -rf -- "$(WORKING_DIR)"; \
	echo "Removed $(WORKING_DIR)"
