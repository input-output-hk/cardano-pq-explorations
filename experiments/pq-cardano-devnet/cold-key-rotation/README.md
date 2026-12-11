# Cold-key rotation

Tests permanent cold-key rotation for the
[migration CIP](https://github.com/dkaidalov/CIPs/tree/pq-migration-cip/CIP-%3F%3F%3F%3F):
pools replace their cold keys while keeping their pool IDs and delegations. The default scenario rotates one
pool from Ed25519 to ML-DSA-44, then to another ML-DSA key, alongside
Ed25519 producers.

## Run

Use the `cold-key-rotation-mldsa` branches in the `external/cardano-node`,
`external/cardano-ledger` and `external/ouroboros-consensus` checkouts.
See [build prerequisites](../BUILDING.md); the tested toolchain is
GHC 9.6.7 and Cabal 3.14.1.0. Leave `PQ_DSIGN_MLDSA44` and
`PQ_KES_MLDSA44` unset for this mixed-scheme build.

From the research repository root:

```sh
make -C experiments/pq-cardano-devnet/cold-key-rotation test
```

Use `COLD_SCHEME=ed25519` for Ed25519-only rotation. Individual targets are
`build`, `test-unit` and `test-network`; `JOBS` controls build parallelism.
The build setup generates an ignored `cabal.project.rotation` in the node
checkout and uses the sibling submodules.

[network.py](network.py) uses the shared [devnet harness](../dozen-devnet/run.sh)
to run twelve nodes on loopback with accelerated epochs. No sudo or network
shaping is required. Each invocation creates a fresh directory under
`runs/` and stops its nodes on exit. Both `runs/` and `results/` are ignored.
Signing helpers live in [tools/](tools/).

## Coverage and limits

`test-unit` runs the native `cold-key-rotation` Cabal suites in
`cardano-ledger-conway`, `cardano-protocol` and `ouroboros-consensus`.
The 100 tests cover authority activation, witnesses, encoding, header
validation, certificate caches and rollback.

The mixed network scenario passed 23 checks, including peer acceptance of
replacement-key blocks, rejection of superseded keys and restart with the
same databases. Pool IDs and delegations remained unchanged.

This is a functional Conway prototype. Hard-fork activation, hybrid
signatures and production signing-tool integration remain unfinished.
These runs do not establish performance or replace the full upstream suites.
