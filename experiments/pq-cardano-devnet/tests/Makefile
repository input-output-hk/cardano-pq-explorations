SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := test
.NOTPARALLEL:

TEST_DIR := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
REPO_DIR := $(abspath $(TEST_DIR)/../../..)
NODE_DIR ?= $(REPO_DIR)/external/cardano-node
PROJECT_FILE ?= $(NODE_DIR)/cabal.project
PROJECT_FILE := $(abspath $(PROJECT_FILE))
CABAL ?= cabal
PYTHON ?= python3
BUILD_DIR ?= $(NODE_DIR)/dist-newstyle
BUILD_DIR := $(abspath $(BUILD_DIR))
CABAL_ARGS ?=

.PHONY: test test-unit test-analysis test-network configure build clean

test: test-analysis test-unit test-network

# Keep the node's existing settings. Create the documented PQ configuration
# only when no local configuration exists, then register this test package.
configure:
	@test -f "$(PROJECT_FILE)" || { echo "Missing Cabal project: $(PROJECT_FILE)" >&2; exit 1; }
	@if [ ! -f "$(PROJECT_FILE).local" ]; then \
	  cat "$(TEST_DIR)/../variants/common.project.local" \
	      "$(TEST_DIR)/../variants/C-pq-signatures.project.local" > "$(PROJECT_FILE).local"; \
	fi
	@if ! grep -Fqx 'packages: $(TEST_DIR)' "$(PROJECT_FILE).local" \
	    && ! grep -Fqx 'packages: $(TEST_DIR)' "$(PROJECT_FILE)"; then \
	  printf '\npackages: %s\n' '$(TEST_DIR)' >> "$(PROJECT_FILE).local"; \
	fi

build: configure
	cd "$(NODE_DIR)" && $(CABAL) build --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" \
	  --builddir="$(BUILD_DIR)" $(CABAL_ARGS) cardano-node cardano-cli pq-header-checks

test-analysis:
	$(PYTHON) -m unittest discover -s "$(TEST_DIR)" -p "test_*.py"

test-unit: build
	cd "$(NODE_DIR)" && $(CABAL) run --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" \
	  --builddir="$(BUILD_DIR)" $(CABAL_ARGS) pq-header-checks

test-network: build
	@cd "$(NODE_DIR)"; \
	CARDANO_NODE="$$($(CABAL) list-bin --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" --builddir="$(BUILD_DIR)" $(CABAL_ARGS) cardano-node)"; \
	CARDANO_CLI="$$($(CABAL) list-bin --project-dir="$(dir $(PROJECT_FILE))" --project-file="$(notdir $(PROJECT_FILE))" --builddir="$(BUILD_DIR)" $(CABAL_ARGS) cardano-cli)"; \
	test -x "$$CARDANO_NODE" && test -x "$$CARDANO_CLI"; \
	export CARDANO_NODE CARDANO_CLI; \
	mkdir -p "$(TEST_DIR)/runs"; \
	RUN_DIR=$$(mktemp -d "$(TEST_DIR)/runs/run-XXXXXXXX"); \
	export WORKING_DIR="$$RUN_DIR/devnet" RESULT_PREFIX="$$RUN_DIR/results"; \
	echo "Network test logs and results: $$RUN_DIR"; \
	$(PYTHON) "$(TEST_DIR)/network.py"

# Keep unfinished runs for inspection; never remove the Cabal build cache.
clean:
	$(PYTHON) "$(TEST_DIR)/clean_runs.py"
