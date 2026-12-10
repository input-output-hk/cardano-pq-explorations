#!/usr/bin/env bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$HOME/leanVM-koalabear"
out="$HOME/koalabear-profile-20261006"
{
  date -u
  git rev-parse HEAD
  git status --short
  rustc +nightly -Vv
  sha256sum target/release/lean-multisig
  lscpu
  nproc
  sudo -n perf --version
  cat .cargo/config.toml
} > "$out/metadata.txt"
git diff > "$out/source.patch"
cp crates/backend/symetric/src/poseidon_utils.rs "$out/poseidon_utils.rs"
cp crates/backend/koala-bear/src/poseidon1_koalabear_16.rs "$out/poseidon1_koalabear_16.rs"
cp crates/lean_prover/src/verify_execution.rs "$out/verify_execution.rs"
cp crates/rec_aggregation/src/single_message_aggregation.rs "$out/single_message_aggregation.rs"
cp crates/rec_aggregation/src/lib.rs "$out/aggregation_lib.rs"
printf 'running\n' > "$out/status"
run() {
  name=$1
  shift
  dir="$out/$name"
  mkdir "$dir"
  printf '%s\n' "$name" > "$out/current"
  KB_PROFILE_DIR="$dir" target/release/lean-multisig "$@" --repeat 3 --json > "$dir/benchmark.json" 2> "$dir/benchmark.log" &
  bench_pid=$!
  for ((i=0;i<1800;i++)); do
    [[ -f "$dir/ready" ]] && break
    kill -0 "$bench_pid" 2>/dev/null || { wait "$bench_pid"; return 1; }
    sleep 0.1
  done
  [[ -f "$dir/ready" ]]
  [[ $(cat "$dir/ready") == "$bench_pid" ]]
  sudo -n perf record -e cpu-clock:u -F 499 --call-graph dwarf,4096 -p "$bench_pid" -o "$dir/perf.data" > "$dir/perf-record.log" 2>&1 &
  perf_pid=$!
  sleep 1
  kill -0 "$perf_pid"
  touch "$dir/go"
  wait "$bench_pid"
  wait "$perf_pid"
  sudo -n perf report -i "$dir/perf.data" --stdio --no-children --sort symbol --percent-limit 0.1 > "$dir/perf-self.txt"
  sudo -n perf report -i "$dir/perf.data" --stdio --children --sort symbol --percent-limit 1 --call-graph graph,1 > "$dir/perf-callgraph.txt"
  sudo -n perf report -i "$dir/perf.data" --stdio --no-children --call-graph none --sort symbol --percent-limit 0 > "$dir/perf-flat.txt"
  sudo -n perf script -i "$dir/perf.data" -F comm,pid,tid,time,event,ip,sym,dso > "$dir/perf-samples.txt"
  sudo -n sha256sum "$dir/perf.data" > "$dir/perf-data.sha256"
  printf '%s 0\n' "$name" >> "$out/completed"
}
run xmss1000-r1 xmss --n-signatures 1000 --log-inv-rate 1
run xmss1000-r4 xmss --n-signatures 1000 --log-inv-rate 4
run rec2x500-r3 recursion --n 2 --xmss-per-leaf 500 --log-inv-rate 3
printf 'complete\n' > "$out/status"
printf 'none\n' > "$out/current"
