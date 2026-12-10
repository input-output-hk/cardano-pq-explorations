#!/usr/bin/env bash
# PQ header devnet: dozen-devnet's twelve-node topology and WAN shaping, run
# with a stock (non-Leios) cardano-node so that a node built with a different
# KES scheme can be measured against the release build.
#
# Unlike dozen-devnet this needs no process-compose, no tx-firehose and no
# Leios genesis: the chain is generated with `cardano-cli latest genesis
# create-testnet-data`, nodes are started as background processes, and the
# transaction submission is available separately. It keeps the topology
# (three block producers, each with three private relays, relays fully
# meshed), the group-aligned addressing and the network-namespace scaffolding
# in scripts/ (copied from dozen-devnet, bridge renamed).
#
# Usage:
#   ./run.sh init          generate genesis, keys and node directories
#   ./run.sh netns-up      create namespaces, bridge and shaping (sudo, TC=1 only)
#   ./run.sh start [NODE..] start all nodes (or the named ones) in the background
#   ./run.sh status        one line per node: pid, tip
#   ./run.sh stop [NODE..] stop all nodes (or the named ones)
#   ./run.sh rotate BP     issue a new KES key and operational certificate for
#                          a block producer and restart it (KES rotation)
#   ./run.sh netns-down    remove namespaces and bridge (sudo)
#   ./run.sh up            init + netns-up + start
#   ./run.sh down          stop + netns-down
#
# Environment (defaults in brackets):
#   WORKING_DIR    [./tmp-devnet]  where everything is written
#   CARDANO_NODE   [cardano-node]  node binary; CARDANO_CLI likewise
#   TC             [1]             1: namespaces + tc shaping (needs sudo, ip, tc)
#                                  0: loopback aliases 127.3.0.x, no shaping
#   RATE           [50mbit]        per-node uplink and downlink cap
#   DELAY          [10ms]          one-way delay; RTT is 2 x DELAY
#   SLOT_LENGTH    [1]             seconds per slot
#   ACTIVE_SLOTS   [0.05]          active slot coefficient f (mainnet block interval)
#   EPOCH_LENGTH   [1200]          slots per epoch
#   SECURITY_PARAM [10]            k
#   MAX_BH_SIZE    [1100]          protocolParams.maxBlockHeaderSize
#   MAX_BB_SIZE    [90112]         protocolParams.maxBlockBodySize
#   MAGIC          [164]           network magic
#   PORT           [3001]          every node listens on the same port
#   NODE_RTS       []              extra RTS options per node, e.g. "-N2"
#   START_DELAY    [30]            seconds between init and systemStart
set -euo pipefail

SOURCE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CONFIG_DIR="$SOURCE_DIR/config"

: "${WORKING_DIR:=$(pwd)/tmp-devnet}"
: "${CARDANO_NODE:=cardano-node}"
: "${CARDANO_CLI:=cardano-cli}"
: "${TC:=1}"
: "${RATE:=50mbit}"
: "${DELAY:=10ms}"
: "${SLOT_LENGTH:=1}"
: "${ACTIVE_SLOTS:=0.05}"
: "${EPOCH_LENGTH:=1200}"
: "${SECURITY_PARAM:=10}"
: "${MAX_BH_SIZE:=1100}"
: "${MAX_BB_SIZE:=90112}"
: "${MAGIC:=164}"
: "${PORT:=3001}"
: "${NODE_RTS:=}"
: "${START_DELAY:=30}"
SLOT_LENGTH_INT=$(printf '%.0f' "$SLOT_LENGTH"); [ "$SLOT_LENGTH_INT" -ge 1 ] || SLOT_LENGTH_INT=1
: "${NS_PREFIX:=pq-devnet}"
: "${BRIDGE:=br-pq}"
export CARDANO_NODE CARDANO_CLI NS_PREFIX BRIDGE

if [ "$TC" = "1" ]; then
  : "${IP_HOST:=172.30.0.1}"
  : "${IP_PREFIX:=172.30.0.}"
else
  : "${IP_PREFIX:=127.3.0.}"
fi

BPS=(bp1 bp2 bp3)
RELAYS=(relay11 relay12 relay13 relay21 relay22 relay23 relay31 relay32 relay33)
NODES=("${BPS[@]}" "${RELAYS[@]}")

# Producer G is at IP_PREFIX(10 * G), its relays at IP_PREFIX(10 * G + R).
node_ip() {
  local name="$1" gr
  case "$name" in
  bp[0-9]) echo "${IP_PREFIX}$((10 * ${name#bp}))" ;;
  relay[0-9][0-9])
    gr="${name#relay}"
    echo "${IP_PREFIX}$((10 * ${gr:0:1} + ${gr:1:1}))"
    ;;
  *) echo "unknown node: $name" >&2; return 1 ;;
  esac
}

# Producers peer with their own relays only; relays with their producer and
# every other relay.
node_peers() {
  local name="$1" r
  case "$name" in
  bp*)
    for r in "${RELAYS[@]}"; do
      [ "${r:5:1}" = "${name#bp}" ] && echo "$r"
    done
    ;;
  relay*)
    echo "bp${name:5:1}"
    for r in "${RELAYS[@]}"; do
      [ "$r" != "$name" ] && echo "$r"
    done
    ;;
  esac
  return 0
}

node_spec() {
  local name specs=()
  for name in "${NODES[@]}"; do specs+=("${name}=$(node_ip "$name")"); done
  echo "${specs[*]}"
}

require() {
  local missing=()
  for c in "$@"; do command -v "$c" >/dev/null 2>&1 || missing+=("$c"); done
  if [ ${#missing[@]} -gt 0 ]; then
    echo "Missing commands: ${missing[*]}" >&2
    exit 1
  fi
}

cmd_init() {
  require "$CARDANO_CLI" "$CARDANO_NODE" jq
  if [ -d "$WORKING_DIR" ]; then
    echo "Error: $WORKING_DIR exists; remove it or set WORKING_DIR" >&2
    exit 1
  fi
  mkdir -p "$WORKING_DIR"
  echo "Node:    $("$CARDANO_NODE" --version | head -1)"
  echo "CLI:     $("$CARDANO_CLI" --version | head -1)"

  local start
  start=$(date -u -d "+${START_DELAY} seconds" +%Y-%m-%dT%H:%M:%SZ)
  local total=${TOTAL_SUPPLY:-10000000000000} delegated=${DELEGATED_SUPPLY:-6000000000000}

  # Three pools with equal delegated stake. The generated KES keys and
  # operational certificates come from whatever KES scheme this cardano-cli
  # was built with, which is the point: a PQ-KES node needs PQ-KES keys.
  "$CARDANO_CLI" latest genesis create-testnet-data \
    --testnet-magic "$MAGIC" \
    --pools 3 \
    --stake-delegators 3 \
    --utxo-keys 1 \
    --total-supply "$total" \
    --delegated-supply "$delegated" \
    --start-time "$start" \
    --out-dir "$WORKING_DIR/genesis" >/dev/null

  # Devnet parameters. Everything else stays at create-testnet-data's defaults.
  local g="$WORKING_DIR/genesis/shelley-genesis.json"
  jq \
    --argjson slotLength "$SLOT_LENGTH" \
    --argjson f "$ACTIVE_SLOTS" \
    --argjson epochLength "$EPOCH_LENGTH" \
    --argjson k "$SECURITY_PARAM" \
    --argjson bh "$MAX_BH_SIZE" \
    --argjson bb "$MAX_BB_SIZE" \
    '.slotLength = $slotLength
     | .activeSlotsCoeff = $f
     | .epochLength = $epochLength
     | .securityParam = $k
     | .updateQuorum = 2
     | .protocolParams.maxBlockHeaderSize = $bh
     | .protocolParams.maxBlockBodySize = $bb
     | .protocolParams.protocolVersion = {major: 9, minor: 0}' \
    "$g" >"$g.tmp" && mv "$g.tmp" "$g"

  # The Byron genesis carries its own k; the node's sanity check compares
  # it with Shelley's.
  local b="$WORKING_DIR/genesis/byron-genesis.json"
  jq --argjson k "$SECURITY_PARAM" '.protocolConsts.k = $k' "$b" >"$b.tmp" && mv "$b.tmp" "$b"

  echo "Genesis: slot ${SLOT_LENGTH}s, f=${ACTIVE_SLOTS}, epoch ${EPOCH_LENGTH}, k=${SECURITY_PARAM}, maxBlockHeaderSize ${MAX_BH_SIZE}, start ${start}"
  echo "KES signing key: $(wc -c <"$WORKING_DIR/genesis/pools-keys/pool1/kes.skey") bytes on disk"

  local name ip dir accessPoints valency
  for name in "${NODES[@]}"; do
    ip=$(node_ip "$name")
    dir="$WORKING_DIR/$name"
    mkdir -p "$dir"
    sed "s/^TraceOptionNodeName: .*/TraceOptionNodeName: $name/" \
      "$CONFIG_DIR/config.yaml" >"$dir/config.yaml"
    accessPoints=$(node_peers "$name" | while read -r peer; do
      echo "{ \"port\": ${PORT}, \"address\": \"$(node_ip "$peer")\" }"
    done | jq -s '.')
    valency=$(echo "$accessPoints" | jq 'length')
    jq --argjson accessPoints "$accessPoints" --argjson valency "$valency" \
      '.localRoots[0].accessPoints = $accessPoints
       | .localRoots[0].hotValency = $valency
       | .localRoots[0].warmValency = $valency' \
      "$CONFIG_DIR/topology.template.json" >"$dir/topology.json"
    for era in byron shelley alonzo conway; do
      ln -sf "../genesis/${era}-genesis.json" "$dir/${era}-genesis.json"
    done
    case "$name" in
    bp*)
      mkdir -p "$dir/keys"
      cp "$WORKING_DIR/genesis/pools-keys/pool${name#bp}"/{kes.skey,vrf.skey,opcert.cert} "$dir/keys/"
      chmod 400 "$dir/keys"/*
      ;;
    esac
  done

  # Record the run for the analysis.
  jq -n \
    --arg node "$("$CARDANO_NODE" --version | head -1)" \
    --arg cli "$("$CARDANO_CLI" --version | head -1)" \
    --arg tc "$TC" --arg rate "$RATE" --arg delay "$DELAY" \
    --arg start "$start" --argjson magic "$MAGIC" \
    --argjson kesKeyBytes "$(wc -c <"$WORKING_DIR/genesis/pools-keys/pool1/kes.skey")" \
    '{node: $node, cli: $cli, tc: $tc, rate: $rate, delay: $delay, systemStart: $start, magic: $magic, kesSkeyFileBytes: $kesKeyBytes}' \
    >"$WORKING_DIR/run.json"
  echo "Initialised $WORKING_DIR"
}

cmd_netns_up() {
  [ "$TC" = "1" ] || { echo "TC=0: nothing to do"; return 0; }
  require ip tc sudo
  sudo env \
    TOOL_PATH="$(dirname "$(command -v ip)")" \
    NS_PREFIX="$NS_PREFIX" BRIDGE="$BRIDGE" \
    NODE_SPEC="$(node_spec)" IP_HOST="$IP_HOST" RATE="$RATE" DELAY="$DELAY" \
    bash "$SOURCE_DIR/scripts/init-namespaces.sh"
}

cmd_netns_down() {
  [ "$TC" = "1" ] || return 0
  sudo env TOOL_PATH="$(dirname "$(command -v ip)")" NS_PREFIX="$NS_PREFIX" BRIDGE="$BRIDGE" \
    bash "$SOURCE_DIR/scripts/teardown-namespaces.sh"
}

# Record explicit lifecycle boundaries for offline analysis. Rotation stops
# only one producer and is deliberately not labelled as a full shutdown.
record_lifecycle() {
  printf '{"event":"%s","at":"%s"}\n' "$1" "$(date -u +%Y-%m-%dT%H:%M:%S.%NZ)" >> "$WORKING_DIR/lifecycle.jsonl"
}

cmd_start() {
  [ -d "$WORKING_DIR/genesis" ] || { echo "Run ./run.sh init first" >&2; exit 1; }
  record_lifecycle start
  local name ip dir pidfile
  local -a which=("${NODES[@]}")
  [ $# -gt 0 ] && which=("$@")
  for name in "${which[@]}"; do
    ip=$(node_ip "$name")
    dir="$WORKING_DIR/$name"
    pidfile="$dir/node.pid"
    if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then
      echo "$name already running (pid $(cat "$pidfile"))"
      continue
    fi
    if [ "$TC" = "1" ]; then
      # The node runs as the invoking user inside the namespace; only the
      # namespace switch needs root.
      # sudo resets the environment twice on this path, so everything the
      # node needs is passed explicitly. sudo also deletes LD_* variables no
      # matter what, so the dynamic library path travels as NODE_LIBS and
      # run-node.sh exports it.
      sudo env NODE_DIR="$dir" IP="$ip" PORT="$PORT" NODE_RTS="$NODE_RTS" \
        CARDANO_NODE="$(command -v "$CARDANO_NODE")" \
        NODE_LIBS="${LD_LIBRARY_PATH:-}" \
        ip netns exec "${NS_PREFIX}:${name}" \
        sudo -u "$(id -un)" --preserve-env=NODE_DIR,IP,PORT,NODE_RTS,CARDANO_NODE,NODE_LIBS \
        bash "$SOURCE_DIR/run-node.sh" >>"$dir/node.log" 2>&1 &
    else
      NODE_DIR="$dir" IP="$ip" PORT="$PORT" NODE_RTS="$NODE_RTS" \
        bash "$SOURCE_DIR/run-node.sh" >>"$dir/node.log" 2>&1 &
    fi
    echo $! >"$pidfile"
    echo "started $name at $ip (pid $!)"
  done
}

cmd_stop() {
  if [ "$#" -eq 0 ] && compgen -G "$WORKING_DIR/*/node.pid" >/dev/null; then
    record_lifecycle stop
  fi
  local name pidfile pid
  local -a which=("${NODES[@]}")
  [ $# -gt 0 ] && which=("$@")
  for name in "${which[@]}"; do
    pidfile="$WORKING_DIR/$name/node.pid"
    [ -f "$pidfile" ] || continue
    pid=$(cat "$pidfile")
    if [ "$TC" = "1" ]; then
      # The pid is sudo's; the node is its grandchild. Kill by name in the
      # namespace instead.
      sudo ip netns pids "${NS_PREFIX}:${name}" 2>/dev/null | xargs -r sudo kill 2>/dev/null || true
    fi
    kill "$pid" 2>/dev/null || true
    rm -f "$pidfile"
    echo "stopped $name"
  done
}

# Rotate a producer's KES key: new KES key pair, new operational certificate
# with the next counter, signed by the pool's cold key from the genesis
# output, then restart the node with its existing database. The next block
# carries the new cold-key authentication; subsequent blocks omit it.
cmd_rotate() {
  local name="${1:?rotate needs a block producer name}"
  case "$name" in bp[0-9]) ;; *) echo "not a block producer: $name" >&2; exit 1 ;; esac
  local pool="$WORKING_DIR/genesis/pools-keys/pool${name#bp}" keys="$WORKING_DIR/$name/keys"
  local period
  period=$(( ( $(date -u +%s) - $(date -u -d "$(jq -r .systemStart "$WORKING_DIR/genesis/shelley-genesis.json")" +%s) ) / SLOT_LENGTH_INT / $(jq -r .slotsPerKESPeriod "$WORKING_DIR/genesis/shelley-genesis.json") ))
  cmd_stop "$name"
  chmod u+w "$keys" "$keys"/* 2>/dev/null || true
  "$CARDANO_CLI" node key-gen-KES \
    --verification-key-file "$keys/kes.vkey" --signing-key-file "$keys/kes.skey"
  "$CARDANO_CLI" node issue-op-cert \
    --kes-verification-key-file "$keys/kes.vkey" \
    --cold-signing-key-file "$pool/cold.skey" \
    --operational-certificate-issue-counter "$pool/opcert.counter" \
    --kes-period "$period" \
    --out-file "$keys/opcert.cert"
  chmod 400 "$keys"/*
  echo "$name: new KES key and certificate (counter $(jq -r .cborHex "$pool/opcert.counter" | cut -c1-20)..., period $period)"
  cmd_start "$name"
}

cmd_status() {
  local name pidfile state tip
  for name in "${NODES[@]}"; do
    pidfile="$WORKING_DIR/$name/node.pid"
    state="down"
    if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then state="pid $(cat "$pidfile")"; fi
    tip=$(grep -h '"AddedToCurrentChain"' "$WORKING_DIR/$name/node.log" 2>/dev/null | tail -1 | jq -r '.data.newtip // empty' 2>/dev/null | cut -c1-16 || true)
    printf '%-8s %-12s tip %s\n' "$name" "$state" "${tip:-?}"
  done
}

case "${1:-}" in
init) cmd_init ;;
netns-up) cmd_netns_up ;;
netns-down) cmd_netns_down ;;
start) shift; cmd_start "$@" ;;
stop) shift; cmd_stop "$@" ;;
rotate) shift; cmd_rotate "$@" ;;
status) cmd_status ;;
up) cmd_init; cmd_netns_up; cmd_start ;;
down) cmd_stop; cmd_netns_down ;;
*)
  sed -n '2,/^set -euo/p' "$0" | grep '^#' | sed 's/^# \{0,1\}//'
  exit 1
  ;;
esac
