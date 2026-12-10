#!/usr/bin/env bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$HOME/leanVM-koalabear"
out="$HOME/koalabear-verification-20261005"
mkdir -p "$out"
{
  date -u
  git rev-parse HEAD
  git status --short
  rustc +nightly -Vv
  sha256sum target/release/lean-multisig
  lscpu
  nproc
  cat .cargo/config.toml
} > "$out/metadata.txt"
git diff > "$out/source.patch"
printf 'running\n' > "$out/status"
run() {
  name=$1
  shift
  printf '%s\n' "$name" > "$out/current"
  /usr/bin/time -v target/release/lean-multisig "$@" --repeat 3 --json > "$out/$name.json" 2> "$out/$name.log"
  printf '%s 0\n' "$name" >> "$out/completed"
}
for n in 500 1000; do
  for r in 1 2 3 4; do
    run "xmss$n-r$r" xmss --n-signatures "$n" --log-inv-rate "$r"
  done
done
for r in 1 3; do
  run "rec2x500-r$r" recursion --n 2 --xmss-per-leaf 500 --log-inv-rate "$r"
done
printf 'complete\n' > "$out/status"
printf 'none\n' > "$out/current"
