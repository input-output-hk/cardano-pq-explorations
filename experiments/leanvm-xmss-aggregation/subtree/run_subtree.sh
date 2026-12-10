#!/usr/bin/env bash
# Run inside an isolated, patched b95e8945 checkout.
set -euo pipefail
out=${1:?output directory}
mkdir -p "$out"
out=$(realpath "$out")
export LEANVM_NUM_THREADS=32
{
  date -u --iso-8601=seconds
  rustc +nightly --version --verbose
  cat .cargo/config.toml
  lscpu
  free -h
  sha256sum crates/xmss/src/xmss.rs crates/xmss/examples/bench_subtree.rs target/release/examples/bench_subtree
} > "$out/metadata.txt"
for h in 12 10 8; do
  BENCH_XMSS_SUBTREE_HEIGHT=$h target/release/examples/bench_subtree 0 control > "$out/control-h$h.jsonl"
done
python3 - "$out" <<'PY'
import json, sys
from pathlib import Path
p = Path(sys.argv[1])
keys = []
for h in (12, 10, 8):
    rows = [json.loads(x) for x in (p / f'control-h{h}.jsonl').read_text().splitlines()]
    assert rows[-1]['status'] == 'passed'
    keys.append(next(r['public_key'] for r in rows if r['op'] == 'parameters'))
assert keys[0] == keys[1] == keys[2], 'split changed public key'
PY
# Rotate height order between trials to reduce ordering bias. No concurrent runs.
for trial in 1 2 3; do
  case "$trial" in 1) heights='12 10 8';; 2) heights='10 8 12';; 3) heights='8 12 10';; esac
  for h in $heights; do
    echo "trial=$trial height=$h started $(date -u --iso-8601=seconds)"
    BENCH_XMSS_SUBTREE_HEIGHT=$h /usr/bin/time -v \
      target/release/examples/bench_subtree "$trial" \
      > "$out/h$h-trial$trial.jsonl" 2> "$out/h$h-trial$trial.time"
    echo "trial=$trial height=$h passed $(date -u --iso-8601=seconds)"
  done
done
printf 'passed\n' > "$out/status.txt"
