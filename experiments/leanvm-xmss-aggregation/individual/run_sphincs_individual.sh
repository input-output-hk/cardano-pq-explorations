#!/usr/bin/env bash
# Run from the pinned leanVM checkout after building the example.
set -euo pipefail
out=${1:?output directory}
mkdir -p "$out"
case "$out" in /*) ;; *) out="$PWD/$out" ;; esac
{
  date -u --iso-8601=seconds
  git rev-parse HEAD
  git diff -- crates/sphincs crates/primitives crates/parallel Cargo.lock .cargo/config.toml
  rustc +nightly --version --verbose
  cat .cargo/config.toml
  lscpu
  free -h
  sha256sum crates/sphincs/examples/bench_sphincs_individual.rs target/release/examples/bench_sphincs_individual
} > "$out/metadata.txt"
cp crates/sphincs/examples/bench_sphincs_individual.rs "$out/bench_sphincs_individual.rs"
for trial in 1 2 3; do
  echo "Trial $trial started $(date -u --iso-8601=seconds)"
  LEANVM_NUM_THREADS=32 /usr/bin/time -v \
    target/release/examples/bench_sphincs_individual "$trial" 1024 \
    > "$out/trial-$trial.jsonl" 2> "$out/trial-$trial.time"
  echo "Trial $trial passed $(date -u --iso-8601=seconds)"
done
printf 'passed\n' > "$out/status.txt"
