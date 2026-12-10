# leanVM build and benchmark commands

Commands for the pinned experiments summarized in the [README](README.md).
Start with setup, then choose the experiment to reproduce:

- [Setup](#setup): source revisions, patches and build environment.
- [Binary-field aggregation](#binary-field-aggregation): proof sizes,
  recursion, rate sweeps and worker counts.
- [Individual signatures](#individual-signatures): key generation,
  signing, verification and XMSS subtree heights.
- [Alternative hashes and fields](#alternative-hashes-and-fields): SHA3,
  KoalaBear verification and profiling, and the mixed-hash experiment.
- [Record and collect results](#record-and-collect-results).

## Setup

### Sources

- Code: [github.com/leanEthereum/leanVM](https://github.com/leanEthereum/leanVM)
  at commit `b95e8945` (2026-09-29). Rust, edition
  2024; the checkout needs a nightly toolchain (it uses an unstable
  `isolate_lowest_one`), although the project's CI targets stable.

### Included source files

Supporting files are grouped by experiment:

- [aggregation/](aggregation/): leaf-rate patch and rate-sweep summary scripts.
- [individual/](individual/): XMSS and SPHINCS single-signature harnesses,
  runners and summary scripts.
- [subtree/](subtree/): XMSS subtree-height patch, benchmark harness,
  runner and summary script.
- [koalabear/](koalabear/): patches, runners and summary scripts for
  verification, profiling and mixed-hash experiments.

Run the local commands from this experiment directory and copy the whole
directory to the benchmark machine.
Set `experiment_dir` to that copy's absolute path in each shell before
changing into an upstream checkout:

```bash
experiment_dir="$HOME/arc-post-quantum-explorations/experiments/leanvm-xmss-aggregation"
test -f "$experiment_dir/aggregation/leaf-rate.patch" || exit 1
```

| Pinned upstream revision | Patch and purpose |
| --- | --- |
| `b95e8945d4f946b127f2624a50b8f90d7e6adf50` | [leaf-rate.patch](aggregation/leaf-rate.patch): independent leaf and root rates |
| `b95e8945d4f946b127f2624a50b8f90d7e6adf50` | [xmss-subtree-height.patch](subtree/xmss-subtree-height.patch): separate key-generation experiment |
| `159465781266ae0fe582bb54e7b8b189e3ca74f7` | [koalabear-leaf-size.patch](koalabear/koalabear-leaf-size.patch), then [koalabear-verification.patch](koalabear/koalabear-verification.patch), then [koalabear-profile.patch](koalabear/koalabear-profile.patch): apply in this order for profiling |
| `159465781266ae0fe582bb54e7b8b189e3ca74f7` | [mixed-outer-hash.patch](koalabear/mixed-outer-hash.patch): separate experiment on an unpatched checkout |

Each patch series applies to the revision shown. Keep independent
experiments in separate checkouts. The `ssh` and `scp` commands below use
`aws-r7i` as an example hostname; replace it with your benchmark machine's
hostname. The dated output paths
identify the recorded runs and should be changed for new measurements.
The saved KoalaBear runners are [verification](koalabear/run_koalabear_verification.sh)
and [profiling](koalabear/run_koalabear_profile.sh); adjust their checkout and output
paths before running them. Raw result bundles are separate from these
source files; the commands generate new results for the summary scripts.

On your local machine, run `mkdir -p aws-logs` from this experiment
directory before downloading result bundles.

### AWS build

Ubuntu 24.04 on an r7i.8xlarge (Sapphire Rapids, 32 vCPUs on 16 cores,
256 GB). The benchmarks use the report's committee sizes of 500 and
1,000 votes.
1,000 votes at the finer rates need well over 16 GB, and 256 GB
removes the question. Only Rust and a C compiler
are needed; the tree uses an unstable standard-library feature, so the
toolchain must be nightly. The report uses commit `b95e8945`. Run the setup blocks in order before choosing a
benchmark below.

```bash
# tools, and a nightly toolchain alongside the existing default
sudo apt update && sudo apt install -y build-essential git pkg-config time
rustup toolchain install nightly
rustc +nightly --version

# clone and pin
git clone https://github.com/leanEthereum/leanVM.git ~/leanVM
cd ~/leanVM
git checkout b95e8945
ls crates                                 # a fresh clone has no crates/whir

# build, with nightly for this command only
cargo +nightly build --release 2>&1 | tail -3
ls -l target/release/leanvm

# record the machine
lscpu | grep -E "Model name|^CPU\(s\)|Thread|Core|Socket"
free -g | sed -n 2p
```

The aggregation commands below run from `~/leanVM` on the benchmark
machine. In a new shell, set `experiment_dir` as above and initialize:

```bash
cd ~/leanVM
B=./target/release/leanvm
K="proof size|proving time|per signature|verifying|Maximum resident"
```

`cargo +nightly` selects the toolchain per command. `--repeat 3` runs
three measured passes after warmup, with a two-second cooldown before
each pass. The first run generates benchmark signers and caches them in
`target/signers-cache`, so it takes longer. `LEANVM_NUM_THREADS` sets the
worker count; `1` selects sequential execution.

## Binary-field aggregation

`--log-inv-rate r` sets the Reed-Solomon rate to 2^-r: larger r means
more redundancy in the proof encoding. Proving time covers one proof
node, including native verification of its signatures and child proofs.
For recursive configurations, leaf generation is timed separately from
the root.

### Single-proof rate sweep

Run on the prepared AWS checkout. These runs use 500 and 1,000 XMSS
votes, followed by a 500-vote SPHINCS control.

```bash
# committee sizes against the rate knob, 8 runs, about 2 minutes
for n in 500 1000; do for r in 1 2 3 4; do
  echo "== xmss $n, rate 1/2^$r =="
  /usr/bin/time -v $B aggregate --xmss $n --log-inv-rate $r --repeat 3 2>&1 | tee xmss$n-r$r.log | grep -E "$K"
done; done

# the stateless variant, sized for a 500-vote committee
/usr/bin/time -v $B aggregate --sphincs 500 --log-inv-rate 1 --repeat 3 2>&1 | tee sphincs500-r1.log | grep -E "$K"
```

### Recursive aggregation at a common rate

Compare two 500-vote leaves with four 250-vote leaves before applying
the independent-rate patch.

```bash
# 1,000 votes as two 500-vote leaves plus one recursion step, and as four
#    250-vote leaves for the shape comparison
for r in 1 2 3 4; do
  echo "== recursion 2x500, rate 1/2^$r =="
  /usr/bin/time -v $B recursion --n 2 --xmss-per-leaf 500 --log-inv-rate $r --repeat 3 2>&1 | tee rec2x500-r$r.log | grep -E "$K"
done
/usr/bin/time -v $B recursion --n 4 --xmss-per-leaf 250 --log-inv-rate 1 --repeat 3 2>&1 | tee rec4x250-r1.log | grep -E "$K"
```

### Thread scaling

The instance has 32 vCPUs on 16 physical cores. This sweep measures
what a smaller aggregator loses and whether 16 or 32 workers is faster.

```bash
# thread scaling at 1,000 votes: what a smaller aggregator machine would lose
for t in 4 8 16 32; do
  echo "== $t threads =="
  LEANVM_NUM_THREADS=$t $B aggregate --xmss 1000 --log-inv-rate 1 --repeat 3 2>&1 | tee xmss1000-r1-t$t.log | grep -E "proving time|verifying"
done
```

### AVX-512 comparison

To isolate AVX-512 on the AWS host, keep native CPU tuning and disable
the AVX-512 foundation feature. Rust also disables its dependent
features, while retaining AVX2, GFNI and carry-less multiplication.
The [paired results](README.md#without-avx-512) use rustc
1.101.0-nightly (2026-09-28), with separate builds from the same source.
Apply the [leaf-rate patch](#independent-leaf-and-root-rates) before
building if comparing the recursive configurations.

```bash
RUSTFLAGS="-C target-cpu=native" CARGO_TARGET_DIR=target-native \
  cargo +nightly build --release --locked --bin leanvm
RUSTFLAGS="-C target-cpu=native -C target-feature=-avx512f" \
  CARGO_TARGET_DIR=target-no-avx512 \
  cargo +nightly build --release --locked --bin leanvm

# Inspect enabled features: no avx512 features should remain.
rustc +nightly -C target-cpu=native -C target-feature=-avx512f --print cfg

export LEANVM_NUM_THREADS=32
for variant in native no-avx512; do
  /usr/bin/time -v "target-$variant/release/leanvm" aggregate \
    --xmss 1000 --log-inv-rate 1 --repeat 3 --cooldown 2
done
```

Use each binary for the leaf and recursion commands below. The recorded
comparison ran three processes per build and configuration, randomizing
the order of each native/no-AVX-512 pair and reusing the same signer
cache. It rebuilt both binaries with the same compiler. These settings
retain other host-specific instructions; the Haswell target below is a
separate portability comparison.

### Portable build

Compare a Haswell-targeted build with the machine-tuned default. The
first AWS attempt used `x86-64-v3` and took 117 s because that target
lacks carry-less multiplication (PCLMULQDQ). That result is a build
misconfiguration; the command below uses `haswell`, which retains the
instruction. The ethlambda team found a portable build faster on their
older Xeons.

```bash
# portable build for comparison with the default, which .cargo/config.toml
#    tunes to the build machine. Use the project's CI target, haswell: it keeps
#    the carry-less multiply (PCLMULQDQ) the field arithmetic needs. x86-64-v3
#    does not include it and falls to a bit-serial path 100 times slower.
RUSTFLAGS="-C target-cpu=haswell" CARGO_TARGET_DIR=target-hsw cargo +nightly build --release 2>&1 | tail -1
/usr/bin/time -v ./target-hsw/release/leanvm aggregate --xmss 1000 --log-inv-rate 1 --repeat 3 2>&1 | tee xmss1000-r1-hsw.log | grep -E "$K"
```

### Independent leaf and root rates

The library allows each proof node its own rate; the benchmark CLI
normally couples them. Apply [leaf-rate.patch](aggregation/leaf-rate.patch) once
to add the `LEAF_LOG_INV_RATE` override. Run the common-rate comparison
above first. Keep this patch applied for the remaining binary-field
aggregation experiments below.

```bash
git apply --check "$experiment_dir/aggregation/leaf-rate.patch" || exit
git apply "$experiment_dir/aggregation/leaf-rate.patch" && git diff --stat
cargo +nightly build --release 2>&1 | tail -1
for r in 3 4; do
  echo "== recursion 2x500, leaves 1/2, step 1/2^$r =="
  LEAF_LOG_INV_RATE=1 /usr/bin/time -v $B recursion --n 2 --xmss-per-leaf 500 --log-inv-rate $r --repeat 3 2>&1 | tee rec2x500-leaf1-step$r.log | grep -E "$K"
done
#     leaves at 1/4 with the step at 1/8 and 1/16, and leaves at 1/8 with
#     the step at 1/16
for r in 3 4; do
  LEAF_LOG_INV_RATE=2 /usr/bin/time -v $B recursion --n 2 --xmss-per-leaf 500 --log-inv-rate $r --repeat 3 2>&1 | tee rec2x500-leaf2-step$r.log | grep -E "$K"
done
LEAF_LOG_INV_RATE=3 /usr/bin/time -v $B recursion --n 2 --xmss-per-leaf 500 --log-inv-rate 4 --repeat 3 2>&1 | tee rec2x500-leaf3-step4.log | grep -E "$K"
```

The [rate-limit explanation](README.md#why-the-rate-stops-at-116)
explains why the supported rates stop at 1/16.

### SPHINCS aggregation at 1,000 votes

The 2026-10-02 run uses the existing release binary at `b95e8945`,
with native CPU instructions and rustc 1.101.0-nightly (2026-09-28).
Its SHA-256 and source diff are in the
metadata.
The existing leaf-rate patch affects only recursion and uses the same
rate at both levels here. On the AWS host, from `~/leanVM`:

```bash
export LEANVM_NUM_THREADS=32

# Direct run: exits 101 with WitnessOutOfRange, log_committed 29.
/usr/bin/time -v target/release/leanvm aggregate \
  --sphincs 1000 --log-inv-rate 1 --repeat 3 \
  > sphincs1000-r1.log 2>&1

# Supported shape: two 500-vote leaves and one combining proof.
LEAF_LOG_INV_RATE=1 /usr/bin/time -v target/release/leanvm recursion \
  --n 2 --xmss-per-leaf 0 --sphincs-per-leaf 500 \
  --log-inv-rate 1 --repeat 3 > rec2x500-sphincs-r1.log 2>&1

# Separate leaf timing, using the same binary and signer cache.
/usr/bin/time -v target/release/leanvm aggregate \
  --sphincs 500 --log-inv-rate 1 --repeat 3 \
  > sphincs500-r1-control.log 2>&1
```

Run these commands sequentially. The direct-run failure is expected;
if using a shell with `set -e`, handle that exit before continuing.
`--repeat 3` measures three proving passes after one discarded warmup,
with the default two-second cooldown before each measured pass. The
verifier checks the final proof three times and reports the mean.
Recursion's proving timer excludes leaf construction; its process
peak RAM includes it. Key and signature preparation are cached outside
the proving timer. The downloaded
run bundle includes
separate runner scripts, statuses and raw logs for all three commands.

### SPHINCS leaf and root rate sweep

For two 500-vote SPHINCS leaves, test all 16 combinations of leaf
and root rate exponents 1 through 4 (rates 1/2 through 1/16). Use
leaf-rate.patch so the CLI can choose them
independently. Keep the security parameters unchanged. On AWS,
from `~/leanVM`, run the commands sequentially:

```bash
export LEANVM_NUM_THREADS=32
out_dir=$(mktemp -d "$PWD/sphincs-rate-sweep.XXXXXX")
for leaf in 1 2 3 4; do
  /usr/bin/time -v target/release/leanvm aggregate \
    --sphincs 500 --log-inv-rate "$leaf" --repeat 3 \
    > "$out_dir/leaf-r${leaf}.log" 2>&1
  for root in 4 3 2 1; do
    LEAF_LOG_INV_RATE="$leaf" /usr/bin/time -v target/release/leanvm recursion \
      --n 2 --xmss-per-leaf 0 --sphincs-per-leaf 500 \
      --log-inv-rate "$root" --repeat 3 \
      > "$out_dir/rec-leaf${leaf}-root${root}.log" 2>&1
  done
done
```

Copy the log directory (`$out_dir`) locally, then summarize it from
this experiment directory:

```bash
python3 aggregation/summarize_sphincs_rates.py /path/to/log-directory
```

The script reads logs for all four leaf runs and all 16 recursive runs,
checking that each completed successfully with three measured proving passes. It
selects the smallest final proof at the CLI's 0.1 KiB precision and,
for tied sizes, the lowest estimated sequential proving cost. That
cost is twice the separately measured leaf mean plus the root mean.
Peak RSS covers the whole process, including leaf proving. Only the
final proof from each run is explicitly verified, three times.

### Four 250-vote SPHINCS leaves

Use the same source, release binary and leaf-rate patch as the
preceding sweep. From `~/leanVM` on AWS:

```bash
export LEANVM_NUM_THREADS=32
/usr/bin/time -v target/release/leanvm aggregate \
  --sphincs 250 --log-inv-rate 1 --repeat 3 \
  > leaf250-r1.log 2>&1
LEAF_LOG_INV_RATE=1 /usr/bin/time -v target/release/leanvm recursion \
  --n 4 --xmss-per-leaf 0 --sphincs-per-leaf 250 \
  --log-inv-rate 4 --repeat 3 > rec4x250-leaf1-root4.log 2>&1
```

Run these sequentially. Estimate total sequential proving as four
times the leaf mean plus the root mean. The recursion CLI times only
the root's aggregate call, while its process peak RSS includes
constructing all four child proofs. Each command performs one proving
warmup, three measured proving passes and three verification calls
on the final proof. The recorded runner and metadata
retain the exact commands and binary identity.

### Two 250-vote leaves for XMSS and SPHINCS

Use the same pinned release binary and leaf-rate patch as the
preceding runs. From `~/leanVM` on AWS, run these sequentially:

```bash
export LEANVM_NUM_THREADS=32
/usr/bin/time -v target/release/leanvm aggregate \
  --xmss 250 --log-inv-rate 2 --repeat 3 > xmss-leaf250-r2.log 2>&1
LEAF_LOG_INV_RATE=2 /usr/bin/time -v target/release/leanvm recursion \
  --n 2 --xmss-per-leaf 250 --sphincs-per-leaf 0 \
  --log-inv-rate 4 --repeat 3 > xmss-rec2x250-leaf2-root4.log 2>&1
/usr/bin/time -v target/release/leanvm aggregate \
  --sphincs 250 --log-inv-rate 1 --repeat 3 > sphincs-leaf250-r1.log 2>&1
LEAF_LOG_INV_RATE=1 /usr/bin/time -v target/release/leanvm recursion \
  --n 2 --xmss-per-leaf 0 --sphincs-per-leaf 250 \
  --log-inv-rate 4 --repeat 3 > sphincs-rec2x250-leaf1-root4.log 2>&1
/usr/bin/time -v target/release/leanvm aggregate \
  --xmss 500 --log-inv-rate 4 --repeat 3 > xmss-single500-r4.log 2>&1
```

The last run is a matching-build single-proof control. The earlier
SPHINCS sweep already supplies its single-500 comparison at all four
rates. Each command performs one proving warmup and three measured
passes, then verifies its final proof three times. Estimate sequential
totals as twice the leaf mean plus the root mean. The
recorded runner and metadata
retain the exact commands and binary identity.

### XMSS rate sweep at 500 votes

The dedicated 500-vote sweep uses two 250-vote XMSS leaves, both at
one common rate, and tests every leaf/root rate combination from 1/2
through 1/16. It runs sequentially on the r7i.8xlarge, using the same `b95e8945` release binary and leaf-rate
patch as the earlier runs. From `~/leanVM` on AWS:

```bash
export LEANVM_NUM_THREADS=32
out_dir=$(mktemp -d "$PWD/xmss-rate-sweep.XXXXXX")
for leaf in 1 2 3 4; do
  /usr/bin/time -v target/release/leanvm aggregate \
    --xmss 250 --log-inv-rate "$leaf" --repeat 3 \
    > "$out_dir/leaf-r${leaf}.log" 2>&1
  for root in 4 3 2 1; do
    LEAF_LOG_INV_RATE="$leaf" /usr/bin/time -v target/release/leanvm recursion \
      --n 2 --xmss-per-leaf 250 --sphincs-per-leaf 0 \
      --log-inv-rate "$root" --repeat 3 \
      > "$out_dir/rec-leaf${leaf}-root${root}.log" 2>&1
  done
done
/usr/bin/time -v target/release/leanvm aggregate \
  --xmss 500 --log-inv-rate 4 --repeat 3 > "$out_dir/single500-r4.log" 2>&1
```

The last run provides the single-proof control. Copy the log directory
(`$out_dir`) locally, then summarize it from this experiment directory:

```bash
python3 aggregation/summarize_xmss_500_rates.py /path/to/log-directory
```

The script uses the log reader in `aggregation/summarize_sphincs_rates.py` and
requires 21 successful runs, each with three measured proving passes.
Sequential totals estimate twice the leaf mean plus the root mean.
The verifier checks only the final proof from each run, three times.
Parallel latency remains an estimate; no concurrent leaves are run.

## Individual signatures

Use the pinned binary-field checkout from [setup](#aws-build). The
subtree-height experiment uses an isolated copy with its own patch.

### Individual leanXMSS benchmark

The harness measures key generation for
8,294,400 slots, signing and native signature verification at the same
`b95e8945` revision. It calls the `xmss` crate directly. Install it as
an example in the pinned checkout; no library changes are needed.
The example uses deterministic public test seeds, unsuitable for
production keys.

From the experiment directory on your local machine, copy the files to the
prepared instance using the `aws-r7i` SSH alias:

```bash
ssh aws-r7i \
  'mkdir -p ~/leanVM/crates/xmss/examples ~/leanxmss-individual-20261002'
scp individual/bench_individual.rs \
  aws-r7i:leanVM/crates/xmss/examples/bench_individual.rs
scp individual/run_individual.sh \
  aws-r7i:leanxmss-individual-20261002/run_individual.sh
```

On the instance:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cd ~/leanVM
cargo +nightly build --release --locked -p xmss --example bench_individual
# Small control matching the aggregation benchmark's 16 active positions.
LEANVM_NUM_THREADS=32 /usr/bin/time -v \
  target/release/examples/bench_individual 16 0 16 \
  > ~/leanxmss-individual-20261002/control.jsonl \
  2> ~/leanxmss-individual-20261002/control.time
# Three distinct full-lifetime keys; 1,024 sequential signatures per key.
bash ~/leanxmss-individual-20261002/run_individual.sh \
  ~/leanxmss-individual-20261002
```

Key generation uses 32 workers. Signing and verification each run
sequentially through the library APIs. Each trial has a small-key
warmup before the full key is generated. Signing records the first
call with an empty subtree cache, 1,024 sequential calls after
`prepare`, eight new-subtree calls, and a separate `prepare` followed
by signing. Full-lifetime subtrees span 4,096 slots. Every position
always signs the same test message, including any repeated calls.

Verification runs ten batches of ten passes over each trial's 1,024
signatures, with warm keys and signatures. Every generated signature
also passes an untimed check. Each sequential signature is tested
against a changed message, index, authentication path and public key;
signing outside the activated range must fail. Timing excludes
serialization, persistent state management and hashing a block into
the 32-byte message digest accepted by the API. Key generation includes
seed generation; the thread pool is initialized before timing.

Fetch and summarize locally, from the experiment directory:

```bash
scp -r \
  aws-r7i:leanxmss-individual-20261002 aws-logs/
python3 individual/summarize_individual.py aws-logs/leanxmss-individual-20261002
```

The summary script checks trial completion
and control counts before calculating statistics. Raw JSONL retains
every signing latency and verification-batch time. GNU `time` records
peak RSS for the complete process, not a separate memory measurement
for each operation. Use a fresh output directory when repeating runs.

### Individual leanSPHINCS benchmark

The leanSPHINCS harness uses the
unmodified `sphincs` crate at `b95e8945`, whose parameters allow 2^24
signing requests per key. Unlike leanXMSS, it takes no active slot
range. Key generation builds the top tree and its public-node cache;
all message-specific lower-tree construction stays inside signing.

Copy the harness and runner from this experiment directory:

```bash
ssh aws-r7i \
  'mkdir -p ~/leanVM/crates/sphincs/examples ~/leansphincs-individual-20261002'
scp individual/bench_sphincs_individual.rs \
  aws-r7i:leanVM/crates/sphincs/examples/
scp individual/run_sphincs_individual.sh \
  aws-r7i:leansphincs-individual-20261002/
```

On the instance:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cd ~/leanVM
cargo +nightly build --release --locked -p sphincs --example bench_sphincs_individual
LEANVM_NUM_THREADS=32 /usr/bin/time -v \
  target/release/examples/bench_sphincs_individual 0 8 \
  > ~/leansphincs-individual-20261002/control.jsonl \
  2> ~/leansphincs-individual-20261002/control.time
bash ~/leansphincs-individual-20261002/run_sphincs_individual.sh \
  ~/leansphincs-individual-20261002
```

The runner measures three distinct deterministic test keys after a
separate warmup key and signature in each process. These are benchmark
seeds, unsuitable for production. Key generation uses 32 workers.
Signing and verification run sequentially per signature, using the
key-generation cache without an extra preparation stage. Each key
signs 1,024 distinct 32-byte messages. Verification uses ten batches
of ten passes over those signatures, matching the leanXMSS sample
counts and warm-input methodology. Payload hashing, serialization,
key reload and transport are excluded from timing.

Untimed checks verify every signature and its serialization roundtrip,
reject changes to the message, randomizer, Merkle path, FORS secret
or public key, and confirm deterministic repeated signing. The key
serializer saves 48 bytes; loading them rebuilds the top tree and cache,
so that compact encoding is not a ready-to-sign memory measurement.

Fetch and summarize from the experiment directory:

```bash
scp -r \
  aws-r7i:leansphincs-individual-20261002 aws-logs/
python3 individual/summarize_sphincs_individual.py aws-logs/leansphincs-individual-20261002
```

The summary script checks completion
and control counts before calculating statistics. Use a fresh output
directory for subsequent runs. Metadata and raw per-signature samples
remain with each result bundle.

### XMSS subtree-height experiment

The patch adds a benchmark-only
`BENCH_XMSS_SUBTREE_HEIGHT` override at key generation. Without it,
the original automatic split remains in effect. The
harness uses deterministic test keys and is not
suitable for production key generation.

Use an isolated copy of `b95e8945`, leaving existing benchmark checkouts
unchanged. From this experiment directory:

```bash
ssh aws-r7i '
  mkdir -p ~/leanxmss-subtree-20261006/source
  git -C ~/leanVM archive b95e8945d4f946b127f2624a50b8f90d7e6adf50 |
    tar -x -C ~/leanxmss-subtree-20261006/source
  git -C ~/leanVM rev-parse b95e8945 > ~/leanxmss-subtree-20261006/revision.txt
'
scp subtree/bench_subtree.rs subtree/xmss-subtree-height.patch \
  subtree/run_subtree.sh aws-r7i:leanxmss-subtree-20261006/
ssh aws-r7i '
  source ~/.cargo/env
  cd ~/leanxmss-subtree-20261006/source
  git apply ../xmss-subtree-height.patch
  mkdir -p crates/xmss/examples
  cp ../bench_subtree.rs crates/xmss/examples/
  cargo +nightly build --release --locked -p xmss --example bench_subtree
  cargo +nightly test --release --locked -p xmss
  bash ../run_subtree.sh ..
'
```

The runner uses 32 threads for key generation and sequential preparation,
signing and verification. It runs heights 12, 10 and 8 with three paired
keys, rotating the height order between trials. The 8,294,400-slot range,
messages and signed slots are identical across heights. For each key:

- 256 signatures use a prepared cache within one height-8 subtree.
- Two unprepared sequences each contain 128 signatures, with gaps of
  256 and 4,096 slots. Each sequence begins with a cache miss.
- A further 128 signatures, spaced 4,096 slots apart, time preparation
  and subsequent signing separately.

These are controlled slot-access patterns, not a simulated Leios
committee schedule. Slots are traversed without real-time waits.
Boundary and tamper checks are outside timing. Ten verification batches
cover all 640 timed signatures per key. Key serialization excludes the
transient lower-tree cache. Upper-tree and cached-subtree sizes count
16-byte hashes, excluding allocator/container overhead; the harness
checks the upper-tree count against serialized key length.

Retrieve only the result artifacts, excluding the source/build tree:

```bash
ssh aws-r7i \
  'tar --exclude=source -czf /tmp/leanxmss-subtree-20261006.tgz -C ~ leanxmss-subtree-20261006'
scp aws-r7i:/tmp/leanxmss-subtree-20261006.tgz /tmp/
tar -xzf /tmp/leanxmss-subtree-20261006.tgz -C aws-logs/
python3 subtree/summarize_subtree.py aws-logs/leanxmss-subtree-20261006
```

The summary script checks sample counts, successful
exits and matching public keys and slot sequences across all three heights.

## Alternative hashes and fields

These experiments use separate worktrees or archived source copies.
Start from the prepared `~/leanVM` checkout, with `experiment_dir` set
to this experiment directory on the benchmark machine.

### SHA3-256 instead of BLAKE2s

The recorded comparison uses the `sha3` revision `9dfcd5d2`
(2026-09-23), one commit after its base `48a90420` (2026-09-20).
It replaces BLAKE2s with SHA3-256
everywhere: the VM opcode, the Flock circuit (Keccak-f[1600] as
R1CS), the PCS Merkle tree, the guest, and the XMSS and SPHINCS
schemes themselves, so the signatures change too. An XMSS
verification takes 138 permutations against 144 compressions. The
authors' commit message reports their own A/B on an 8-core Zen
machine, 2.6 times slower proving and a 15% larger proof, and names
the cause: a Keccak permutation's witness is 2^16 bits against 2^14
for a BLAKE2s compression.

No SHA-256 variant was available in the upstream checkout inspected on
2026-09-30. The SHA3 revision and its base were built in separate
worktrees and run on the r7i.8xlarge that day. The comparison is against the base
commit, not main, since main gained speed in the nine days between.

The direct 1,000-vote SHA3 run is expected to exit 101 at final
verification with `Snark(PublicInput)`; the two-leaf configuration
verifies. If using `set -e` with `pipefail`, handle that expected failure
before continuing the comparison.

```bash
cd ~/leanVM
K="proof size|proving time|per signature|verifying|Maximum resident"
git fetch origin 9dfcd5d2bbf534afe3992c094990c5245ee3a30a
git worktree add --detach ../leanVM-sha3 9dfcd5d2bbf534afe3992c094990c5245ee3a30a
git worktree add --detach ../leanVM-sha3-base 48a904208d682848dac0e18ef8b01ebfc40df9ad
(cd ../leanVM-sha3 && cargo +nightly build --release)
(cd ../leanVM-sha3-base && cargo +nightly build --release)
for v in sha3 sha3-base; do
  for n in 500 1000; do
    /usr/bin/time -v ../leanVM-$v/target/release/leanvm aggregate --xmss $n --log-inv-rate 1 --repeat 3 2>&1 | tee xmss$n-r1-$v.log | grep -E "$K"
  done
  /usr/bin/time -v ../leanVM-$v/target/release/leanvm recursion --n 2 --xmss-per-leaf 500 --log-inv-rate 1 --repeat 3 2>&1 | tee rec2x500-r1-$v.log | grep -E "$K"
done
```

See the [SHA3 comparison](README.md#other-findings-and-limits).

### KoalaBear and Poseidon

The `koalabear` branch (`15946578`, frozen 2026-09-03) is the design
leanVM used before binary fields: a 31-bit prime field with a
degree-5 extension, Poseidon as the hash, SuperSpartan with Logup
buses, and WHIR. Its README puts it at about 124 bits of provable
security with 124-bit XMSS digests, and says 128 bits would need
bigger digests or a bigger prime at a performance cost. The authors
left it for the binary-field design to get 128 bits with a
traditional hash. The default build is the proven Johnson regime,
as on main.

Built with nightly in a worktree, on the r7i.8xlarge (2026-09-30).
Its CLI has one rate flag for the whole topology, so leaves and step
share a rate; its recursion hardcodes 775 votes per leaf, so
koalabear-leaf-size.patch adds
`--xmss-per-leaf`. The `--json` report gives time, proof size, VM
cycles and memory per node; it does not time verification without
instrumentation. The [verification run](#koalabear-verification-timing)
below adds that measurement. Peak RAM is the process's, from `/usr/bin/time`.

```bash
cd ~/leanVM
git worktree add --detach ../leanVM-koalabear 159465781266ae0fe582bb54e7b8b189e3ca74f7
cd ../leanVM-koalabear && git apply "$experiment_dir/koalabear/koalabear-leaf-size.patch" && cargo +nightly build --release && cd ~/leanVM
B=../leanVM-koalabear/target/release/lean-multisig
for r in 1 2 3 4; do /usr/bin/time -v $B xmss --n-signatures 1000 --log-inv-rate $r --repeat 3 --json > xmss1000-r$r-koalabear.json 2> xmss1000-r$r-koalabear.log; done
/usr/bin/time -v $B xmss --n-signatures 500 --log-inv-rate 1 --repeat 3 --json > xmss500-r1-koalabear.json 2> xmss500-r1-koalabear.log
for r in 1 3; do /usr/bin/time -v $B recursion --n 2 --xmss-per-leaf 500 --log-inv-rate $r --repeat 3 --json > rec2x500-r$r-koalabear.json 2> rec2x500-r$r-koalabear.log; done
```

See the [KoalaBear results](README.md#koalabear-verification).

### KoalaBear verification timing

Use the `15946578` checkout from the
[KoalaBear build](#koalabear-and-poseidon), with its existing
`--xmss-per-leaf` patch. Apply
koalabear-verification.patch once and
rebuild to record 30 warm verification calls on each final root proof.
No proof-system parameters change. The branch automatically uses all
32 available threads for proving and one thread for verification.

From this experiment directory, upload the instrumentation and saved
runner to the instance:

```bash
scp koalabear/koalabear-verification.patch aws-r7i:
scp \
  koalabear/run_koalabear_verification.sh \
  aws-r7i:run-koalabear-verification.sh
```

On the instance, start from that checkout before the timing patch:

```bash
source "$HOME/.cargo/env"
cd ~/leanVM-koalabear
git apply --check ~/koalabear-verification.patch
git apply ~/koalabear-verification.patch
cargo +nightly build --release
bash ~/run-koalabear-verification.sh
```

The saved runner tests single proofs at 500 and 1,000 votes for all
four rates, plus two 500-vote leaves and a root at coupled rates 1/2
and 1/8. It uses three proving passes per node after warmup. Change
its output directory before repeating a completed run, so earlier
logs are preserved and completion records are not appended together.
The instance used for the recorded run already has the timing patch.

Fetch and validate the results locally:

```bash
scp -r \
  aws-r7i:koalabear-verification-20261005 aws-logs/
python3 koalabear/summarize_koalabear_verification.py \
  aws-logs/koalabear-verification-20261005
```

The [README](README.md#koalabear-verification) reports the means and
explains which verification work is included in the timer.

### KoalaBear verifier profiling

The profiling run keeps commit `15946578`, the leaf-size patch and the
verification-timing patch from the
[verification run](#koalabear-verification-timing).
Apply koalabear-profile.patch on top of those
patches. It adds an opt-in diagnostic phase to the benchmark, leaving
cryptographic code and the ordinary timing loop unchanged.

From this experiment directory:

```bash
scp koalabear/koalabear-profile.patch aws-r7i:
ssh aws-r7i \
  'mkdir -p ~/koalabear-profile-20261006'
scp \
  koalabear/run_koalabear_profile.sh \
  aws-r7i:koalabear-profile-20261006/run.sh
```

On the instance, starting from the preceding verification build:

```bash
source "$HOME/.cargo/env"
cd ~/leanVM-koalabear
git apply --check ~/koalabear-profile.patch
git apply ~/koalabear-profile.patch
cargo +nightly build --release
bash ~/koalabear-profile-20261006/run.sh
```

The recorded instance already has these patches. Use a fresh output
folder in the runner before repeating it. The harness uses
`KB_PROFILE_DIR` only for the measured topology, after its ordinary
30-call verification loop. It times 30 further verifications split
into key checks, public-input construction, proof cloning and the
inner verifier. It then writes a `ready` file containing its PID and
waits for a `go` file before 300 calls to the normal verifier API.

The runner attaches Linux `perf` to that process after proving has
finished. It records user CPU samples at 499 Hz with 4,096-byte DWARF
stack samples, then releases the harness. `sudo -n perf` is needed
under this instance's existing `perf_event_paranoid=4` setting; no
system profiling settings were changed. Results use exclusive flat
symbol samples, not summed inclusive call stacks.

The runner writes raw `perf.data`, exported samples and flat symbol
reports. To copy its text results and raw profiles without the saved
binaries or the earlier unsuccessful profiling attempt:

```bash
ssh aws-r7i \
  'sudo -n tar -czf /tmp/koalabear-profile-20261006.tgz --exclude=lean-multisig-before --exclude=lean-multisig-profile --exclude=pre-profile-attempt -C /home/ubuntu koalabear-profile-20261006'
scp \
  aws-r7i:/tmp/koalabear-profile-20261006.tgz /tmp/
tar -xzf /tmp/koalabear-profile-20261006.tgz --no-same-owner -C aws-logs/
python3 koalabear/summarize_koalabear_profile.py aws-logs/koalabear-profile-20261006
```

The local bundle gzip-compresses `perf.data` and exported sample text.
The summary script accepts compressed or uncompressed raw profiles,
checks their SHA-256 hashes and validates sample counts. The exact
profiled binary is retained on AWS at
`~/koalabear-profile-20261006/lean-multisig-profile`; its hash is in the
metadata. Decoding and verifier initialization are excluded, as in
the earlier verification measurements.

### Poseidon leaves with a BLAKE2s root

The experimental patch applies directly to
KoalaBear commit `159465781266ae0fe582bb54e7b8b189e3ca74f7`, without the
earlier leaf-size or profiling patches. It includes the example harness
and dependency lockfile, and sends signer-cache progress messages to
stderr so an empty cache does not contaminate the JSONL logs.
The [README](README.md#poseidon-leaves-with-a-blake2s-root)
explains the security limitation of its BLAKE2s adapter.

On the benchmark machine, start in this experiment directory and use a
fresh output directory. The checkout must contain the pinned commit.

```bash
set -euo pipefail
experiment_dir="$PWD"
leanvm_checkout="$HOME/leanVM-koalabear"
mixed_run=$(mktemp -d "$HOME/leanvm-mixed-hash.XXXXXX")
mkdir "$mixed_run/source"
git -C "$leanvm_checkout" archive 159465781266ae0fe582bb54e7b8b189e3ca74f7 |
  tar -x -C "$mixed_run/source"
cd "$mixed_run/source"
git apply --check "$experiment_dir/koalabear/mixed-outer-hash.patch"
git apply "$experiment_dir/koalabear/mixed-outer-hash.patch"
cargo +nightly build --release --locked --example mixed_outer > ../build.log 2>&1
cargo +nightly test --release --locked -p symetric outer_hash::tests > ../hash-tests.log 2>&1
export RUST_MIN_STACK=536870912
export SIGNERS_CACHE_DIR="$leanvm_checkout/target/signers-cache"
/usr/bin/time -v target/release/examples/mixed_outer 8 1 blake2s 1 > ../smoke.jsonl 2> ../smoke.time
for n in 250 500; do
  for rate in 1 3; do
    for mode in poseidon blake2s; do
      label="n${n}-r${rate}-${mode}"
      /usr/bin/time -v target/release/examples/mixed_outer "$n" "$rate" "$mode" 3 \
        > "../${label}.jsonl" 2> "../${label}.time"
      printf '%s\tok\n' "$label" >> ../completed.tsv
    done
  done
done
printf 'done\n' > ../DONE
python3 "$experiment_dir/koalabear/summarize_mixed_outer.py" "$mixed_run"
```

The first argument is votes per leaf, the second is the logarithm of
the inverse rate (`1` for 1/2, `3` for 1/8), and the last is the number
of measured root calls after one warmup. The prover automatically uses
the available CPU count, 32 on the measured r7i.8xlarge. This old branch
does not honour `LEANVM_NUM_THREADS`. The process-wide hash selector
supports one top-level operation at a time; run the configurations
sequentially as above. The signer cache contains benchmark keys only.

The original runner and logs
include hardware and compiler metadata, binary and lockfile hashes,
and a manifest of the tested source. The source was retained on the benchmark host in
`~/leanvm-mixed-hash-20261009/source`.

## Record and collect results

Per run: signatures, rate, proof size, proving time, peak memory,
verification time, and the ratio to the authors' M4 Max figure.

Bundle the baseline aggregation logs from `~/leanVM` on the instance:

```bash
# bundle the logs on the instance ...
tar czf leanvm-logs-$(date +%F).tgz *.log && ls -l leanvm-logs-*.tgz
# ... then fetch them to your local machine, with the key and address used for ssh:
#   scp -i ~/.ssh/your-key.pem ubuntu@<instance-address>:~/leanVM/leanvm-logs-*.tgz .
```
