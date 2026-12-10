#!/bin/bash
# Header-size and body-size sweeps of Praos block diffusion in the Rust Leios
# simulator (sim-cli), Praos-only configuration.
#
# usage: sweep.sh TOPOLOGY.yaml SLOTS [tcp|notcp]
#   TOPOLOGY  path to a topology file with the bandwidth and core count already
#             set: topologies/topology-v3-bw10.yaml (100 nodes),
#             topologies/topology-v2-bw10.yaml (750) or
#             topologies/topology-v4-mainnet-fixed-bw10.yaml (2,685) are
#             committed; fetch-topologies.sh builds other bandwidth variants
#   SLOTS     simulated slots; one block every 20 slots on average
#   tcp       (default) TCP congestion-window model on; notcp switches it off
#
# environment:
#   EXTRA     extra parameter files layered on top of the base config, space separated
#             (e.g. config/txs-mainnet-load.yaml config/verify-vrf-10ms.yaml)
#   TAG       short label inserted into run names when EXTRA is used (e.g. txs)
#   HEADERS   header sizes to run at an empty body (default: the eight below)
#   BODIES    body sizes to run at today's 870 B header (default: the seven below)
#   SIM_CLI   path to the sim-cli binary; defaults to the submodule build
#   OUTDIR    where traces go (default ./runs); gzipped JSONL, 10 to 60 MB per run
#
# Run names: <topology file basename>-[notcp-][TAG-]h<header> or ...-b<body>,
# e.g. topology-v2-bw10-notcp-h4106.
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
TOPOFILE=$1; SLOTS=$2; MODE=${3:-tcp}
TOPO=$(basename "$TOPOFILE" .yaml)
SIM_CLI=${SIM_CLI:-$HERE/../../external/leios-tools/sim-rs/target/release/sim-cli}
OUTDIR=${OUTDIR:-$HERE/runs}
case $MODE in
  tcp)   BASE=$HERE/config/praos-base.yaml; PREFIX="" ;;
  notcp) BASE=$HERE/config/praos-base-notcp.yaml; PREFIX="notcp-" ;;
  *) echo "mode must be tcp or notcp" >&2; exit 1 ;;
esac
[[ -n ${TAG:-} ]] && PREFIX="$PREFIX$TAG-"
EXTRA_ARGS=(); for f in ${EXTRA:-}; do EXTRA_ARGS+=(-p "$f"); done
[[ -x $SIM_CLI ]] || { echo "sim-cli not found at $SIM_CLI (set SIM_CLI)" >&2; exit 1; }
[[ -s $TOPOFILE ]] || { echo "topology file $TOPOFILE not found (fetch-topologies.sh builds the -bw variants)" >&2; exit 1; }
mkdir -p "$OUTDIR"

run() { # tag header-bytes body-bytes
  local tag=$1 h=$2 b=$3
  local out=$OUTDIR/$TOPO-$PREFIX$tag
  printf 'rb-head-size-bytes: %s\nrb-body-legacy-praos-payload-avg-size-bytes: %s\n' "$h" "$b" > "$out.yaml"
  "$SIM_CLI" "$TOPOFILE" "$out.jsonl" -p "$BASE" "${EXTRA_ARGS[@]}" -p "$out.yaml" --slots "$SLOTS" \
      > "$out.stdout" 2> "$out.stderr"
  gzip -f "$out.jsonl"
  echo "done $out"
}

# Header sweep at an empty body: today's 870 B, the two PQ-PRAOS section 2b
# candidates (2,938 and 4,106 B; 2,500 B stands in for the smaller one),
# sizes named in PQ-PRAOS section 5, and both sides of the two TCP flight
# boundaries the ΔQ model predicts (14.6 kB and 43.8 kB).
for h in ${HEADERS-870 2500 4106 10000 14000 16000 30000 45000}; do run h$h $h 0; done
# Body sweep at today's header, matching the PoolTool bins of
# experiments/mainnet-block-propagation.
for b in ${BODIES-2000 5000 10000 20000 40000 64000 90000}; do run b$b 870 $b; done
