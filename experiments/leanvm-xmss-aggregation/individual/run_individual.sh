#!/usr/bin/env bash
# Run from the pinned leanVM checkout after installing bench_individual.rs.
set -euo pipefail
out=${1:?output directory}
mkdir -p "$out"
case "$out" in /*) ;; *) out="$PWD/$out" ;; esac
{
  date -u --iso-8601=seconds
  git rev-parse HEAD
  git diff -- crates/xmss crates/primitives crates/parallel Cargo.lock .cargo/config.toml
  rustc +nightly --version --verbose
  cat .cargo/config.toml
  lscpu
  free -h
  sha256sum crates/xmss/examples/bench_individual.rs target/release/examples/bench_individual
} > "$out/metadata.txt"
cp crates/xmss/examples/bench_individual.rs "$out/bench_individual.rs"
for trial in 1 2 3; do
  echo "Full-lifetime trial $trial started $(date -u --iso-8601=seconds)"
  LEANVM_NUM_THREADS=32 /usr/bin/time -v \
    target/release/examples/bench_individual 8294400 "$trial" 1024 \
    > "$out/full-$trial.jsonl" 2> "$out/full-$trial.time"
  echo "Full-lifetime trial $trial passed $(date -u --iso-8601=seconds)"
done
printf 'passed\n' > "$out/status.txt"
