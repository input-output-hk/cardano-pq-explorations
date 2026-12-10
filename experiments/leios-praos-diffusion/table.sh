#!/bin/bash
# Summarise a sweep as a markdown table, and as CSV when CSV=path is set.
# usage: table.sh TOPOLOGY.yaml [tcp|notcp] > results/NAME.md
#        TOPOLOGY.yaml and the mode are the same arguments the sweep was run with
# env:   TAG, OUTDIR as in sweep.sh; CSV=path also writes a CSV
#        UNTIL=seconds excludes events at or after the simulation stop time
set -euo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
TOPOFILE=$1; MODE=${2:-tcp}
TOPO=$(basename "$TOPOFILE" .yaml)
OUTDIR=${OUTDIR:-$HERE/runs}
[[ $MODE == notcp ]] && PREFIX="notcp-" || PREFIX=""
[[ -n ${TAG:-} ]] && PREFIX="$PREFIX$TAG-"
[[ -s $TOPOFILE ]] || { echo "topology file $TOPOFILE not found" >&2; exit 1; }
ANALYSIS_ARGS=()
[[ -n ${UNTIL:-} ]] && ANALYSIS_ARGS+=(--until "$UNTIL")

echo "| run | header B | block B | header p50 | header p95 | block p50 | block p95 | block p95 stake-wtd | block max |"
echo "|---|--:|--:|--:|--:|--:|--:|--:|--:|"
[[ -n ${CSV:-} ]] && echo "label,blocks,header_bytes,size_bytes,h_p50,h_p95,b_p50,b_p95,b_p95_stake,b_max" > "$CSV"
for f in h870 h2500 h4106 h10000 h14000 h16000 h30000 h45000 b2000 b5000 b10000 b20000 b40000 b64000 b90000; do
  g=$OUTDIR/$TOPO-$PREFIX$f.jsonl.gz; [[ -e $g ]] || continue
  line=$(python3 "$HERE/analyze.py" "$g" "$TOPOFILE" --label "$f" "${ANALYSIS_ARGS[@]}" --csv | tail -1)
  [[ -n ${CSV:-} ]] && echo "$line" >> "$CSV"
  echo "$line" | awk -F, '{printf "| %s | %s | %s | %.0f | %.0f | %.0f | %.0f | %.0f | %.0f |\n",$1,$3,$4,$5*1000,$6*1000,$7*1000,$8*1000,$9*1000,$10*1000}'
done
