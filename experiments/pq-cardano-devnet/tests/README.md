# Header validation checks

These checks use the node's `StandardCrypto` and consensus validation
functions. They cover header encoding, cold authentication, KES (key
evolving signature) integrity, substitution of unsigned certificate
fields, rotation, rollback, expiry boundaries and consensus-state
serialization.

Install the [build prerequisites](../BUILDING.md), then run from this
directory:

```shell
make test
```

This runs the analyser regression checks, builds the node, CLI and Haskell
checks, runs the Haskell checks, then
launches the twelve-node network test. The network test takes several
minutes and requires Linux network namespaces and working `sudo` access,
as described in the [run instructions](../README.md#reproduce-the-experiments). It submits no
transactions. Do not run it alongside another instance of this devnet.

The Makefile reuses `external/cardano-node/cabal.project.local`. If that
file is missing, it creates it from the common settings and the
`C-pq-signatures` variant. It registers the test package without replacing
existing settings. An existing configuration must use that ML-DSA variant
for the network test's header-size checks to pass.

Each network run gets a new directory under `tests/runs/`, containing node
logs, databases and `results.*` files. These files are Git-ignored. The
network runner stops the nodes and removes namespaces when it finishes.

After a test finishes, remove generated run data with:

```shell
make clean
```

This deletes completed runs under `tests/runs/`, including their logs,
keys, databases and results. Active or unfinished runs, runs with cleanup
errors, and runs with live node PIDs are preserved for inspection. It
leaves the Cabal build cache and committed experiment results untouched.

To run a suite separately:

```shell
make test-analysis   # analyser checks; no build or network required
make test-unit
make test-network
```

To reuse a different build directory or Cabal project:

```shell
make test BUILD_DIR=/path/to/build-directory
make test PROJECT_FILE=/path/to/cabal.project NODE_DIR=/path/to/cardano-node
```

`BUILD_DIR` defaults to the node's `dist-newstyle` directory. `CABAL`,
`PYTHON` and `CABAL_ARGS` can also be overridden. Both suites use the same
project and build directory.

Network rotation and restart checks use [dozen-devnet/](../dozen-devnet/).
The Haskell executable checks snapshot serialization in memory; a network
restart separately checks recovery from the node's database.

If native libraries were installed outside the system search paths, set
`LD_LIBRARY_PATH` to their library directories before running the checks.

The script requires namespace permissions and an unused working directory.
It runs twelve nodes at 50 ms one-way delay and 50 Mbit/s (`RATE=50mbit`), checks agreement
before and after a producer rotation, then restarts all nodes with their
databases intact. It records tip queries, block sizes and replay traces in
`$RESULT_PREFIX.checks.json`. The Makefile sets a fresh prefix for each
run. When invoking `network.py` directly, set `RESULT_PREFIX` to preserve
earlier results; its default is `results/container-tc-I-50ms.*`.
Diffusion statistics cover only the initial uninterrupted run; restart-related connection closures are excluded from that sample.
The snapshot interval is 20 slots, with a one-second rate limit and no
additional snapshot delay for this functional test.
