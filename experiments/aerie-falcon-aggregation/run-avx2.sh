#!/usr/bin/env bash
# Build and measure on the AWS host; call prepare-avx2.py first.
set -euo pipefail
checkout=$(realpath "${1:?checkout path}")
run_dir=$(realpath "${2:?fresh prepared output directory}")
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
cd "$checkout"
export RUSTFLAGS='-C target-cpu=haswell'
export CARGO_TARGET_DIR="$run_dir/target"
export AERIE_SIMD_BACKEND=avx2 AERIE_KECCAK_BACKEND=avx2
export AKITA_AVX512_NTT=0 AKITA_SCALAR_NTT=0
rustc -C target-cpu=haswell --print cfg > "$run_dir/target-cfg.txt"
if grep -q avx512 "$run_dir/target-cfg.txt"; then
    echo 'Unexpected AVX-512 compile-time feature' >&2
    exit 1
fi
cargo --config "$run_dir/vendor-config.toml" --offline bench --locked \
    -p aerie-bench \
    --features falcon-bench,aerie-simd/backend-override,aerie-keccak/backend-override \
    --bench falcon --no-run --message-format=json \
    > "$run_dir/build.jsonl" 2> "$run_dir/build.log"
python3 "$script_dir/run.py" "$checkout" "$run_dir" --backend avx2
python3 "$script_dir/summarize.py" "$run_dir"
