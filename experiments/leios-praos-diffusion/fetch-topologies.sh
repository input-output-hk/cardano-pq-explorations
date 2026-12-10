#!/bin/bash
# Build the topology files the runs read, from the mainnet-derived topologies
# in the ouroboros-leios repository at a pinned commit.
#
# Layout:
#   topologies/raw/   downloads and intermediates (ignored by git): the upstream
#                     YAML files, the v4 meta.json sidecar, the RIPE Atlas
#                     tables and the latency-repaired v4 file
#   topologies/       finished files with link bandwidth and core count set,
#                     named <topology>-bw<BW>.yaml; these are committed
#
# The rewrite is the same one IOG's run.sh scripts apply (the files ship 1 Gb/s
# and 6 cores). topology-v4-mainnet has its latencies repaired first by
# fix-topology-v4.py (fixed seed, byte-identical output), so its finished
# file is topology-v4-mainnet-fixed-bw<BW>.yaml.
#
# usage: fetch-topologies.sh [OUTDIR]          (default: ./topologies)
# env:   BW=10          link bandwidth in Mb/s
#        CPU_COUNT=4    vCPU per node
#        TOPOS="topology-v3 topology-v2 topology-v4-mainnet"
#
# topology-v3: micro-mainnet, 100 nodes.  topology-v2: mini-mainnet, 750 nodes.
# topology-v4-mainnet: 2,685 nodes, one per pool, 9 MB download.  v2 and v3 are
# JSON-style YAML, v4 is block-style; the sed handles both spellings.
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
COMMIT=2aa9f7edbc09601f74bb55fa610927266e75c972   # ouroboros-leios, 2026-09-28
BASE=https://raw.githubusercontent.com/input-output-hk/ouroboros-leios/$COMMIT/data/simulation/pseudo-mainnet
OUT=${1:-$HERE/topologies}
RAW=$OUT/raw
BW=${BW:-10}
CPU_COUNT=${CPU_COUNT:-4}
TOPOS=${TOPOS:-"topology-v3 topology-v2 topology-v4-mainnet"}

mkdir -p "$RAW"
for t in $TOPOS; do
  [[ -s "$RAW/$t.yaml" ]] || curl -fsSL "$BASE/$t.yaml" -o "$RAW/$t.yaml"
  src=$RAW/$t.yaml; name=$t
  if [[ $t == topology-v4-mainnet ]]; then
    # Repair the latencies first; the script fetches its own inputs into RAW.
    src=$RAW/$t-fixed.yaml; name=$t-fixed
    [[ -s $src ]] || python3 "$HERE/fix-topology-v4.py" --in "$RAW/$t.yaml" --out "$src"
  fi
  sed -e 's/"bandwidth-bytes-per-second":125000000/"bandwidth-bytes-per-second":'"$((125000 * BW))"'/g' \
      -e 's/bandwidth-bytes-per-second: 125000000$/bandwidth-bytes-per-second: '"$((125000 * BW))"'/' \
      -e 's/"cpu-core-count":6,/"cpu-core-count":'"$CPU_COUNT"',/g' \
      -e 's/cpu-core-count: 6$/cpu-core-count: '"$CPU_COUNT"'/' \
      "$src" > "$OUT/$name-bw$BW.yaml"
  echo "$OUT/$name-bw$BW.yaml: $(grep -c 125000000 "$OUT/$name-bw$BW.yaml") links left at 1 Gb/s (expect 0)"
done
