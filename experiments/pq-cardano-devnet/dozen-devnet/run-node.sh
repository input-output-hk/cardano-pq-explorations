#!/usr/bin/env bash
# Start one cardano-node inside its node directory. Called by run.sh, possibly
# through `ip netns exec`, with NODE_DIR, IP, PORT and NODE_RTS in the
# environment. Block producers are recognised by the presence of keys/.
set -euo pipefail

cd "$NODE_DIR"
rm -f node.socket

# Library path for a node binary built against libraries outside the system
# directories; passed as NODE_LIBS because sudo strips LD_* variables.
if [ -n "${NODE_LIBS:-}" ]; then
  export LD_LIBRARY_PATH="${NODE_LIBS}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi

FORGE_ARGS=()
if [ -f "keys/vrf.skey" ]; then
  FORGE_ARGS=(
    --shelley-vrf-key "keys/vrf.skey"
    --shelley-kes-key "keys/kes.skey"
    --shelley-operational-certificate "keys/opcert.cert"
  )
fi

RTS_ARGS=()
if [ -n "${NODE_RTS:-}" ]; then
  # shellcheck disable=SC2206
  RTS_ARGS=(+RTS ${NODE_RTS} -RTS)
fi

exec "${CARDANO_NODE:-cardano-node}" run \
  --config "config.yaml" \
  --host-addr "$IP" \
  --port "$PORT" \
  --topology "topology.json" \
  --database-path "db" \
  --socket-path "node.socket" \
  "${FORGE_ARGS[@]}" \
  "${RTS_ARGS[@]}"
