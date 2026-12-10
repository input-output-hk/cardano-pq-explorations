# Build and reproduce the current measurements

These commands create a fresh checkout of the pinned
[LaZer library](https://github.com/lazer-crypto/lazer) and apply the local
`FIX_LING_SPLIT` fix used for the current results. The
[README](README.md) gives the measurements and explains what the benchmarks prove.

## Included source files

The local fix is supplied as two patches:
[LaBRADOR arithmetic fix](patches/0001-labradoodle-fix-ling-crt-overflow.patch)
and [LaZer build flag](patches/0002-lazer-main-Makefile-enable-FIX_LING_SPLIT.patch).
Apply both to the pinned revisions below.

The [benchmark runner](run_public_inputs_benchmark.py) uses the
[public-input driver](bench_falcon_public_inputs.py) and
[hash helper](bench_falcon_hash.c). The
[hash validation harness](test_falcon_hash.c) and
[individual-signature harness](bench_falcon_single.c) are also included.
All are in this directory; no files from a private benchmark machine
are needed to build them.

## Requirements

Use Ubuntu 24.04 and an Ice Lake-class AVX-512 CPU with AVX512BW, VNNI,
VBMI, VBMI2 and VAES. Build and run on that machine because the build
uses `-march=native`. Our measurements used an AWS r7i.8xlarge with an
Intel Xeon Platinum 8488C.

Copy this experiment directory, including its patches and C harness,
onto the benchmark machine first. Run the following in Bash, adjusting
`experiment_dir` to its location. `lazer_dir` must name a new directory.

```bash
experiment_dir="$HOME/arc-post-quantum-explorations/experiments/lazer-falcon-aggregation"
lazer_dir="$HOME/lazer-main"
test -f "$experiment_dir/bench_falcon_single.c" || exit
lscpu
sudo apt update
sudo apt install -y build-essential git cmake make unzip libgmp-dev \
  libmpfr-dev python3 python3-dev python3-pip python3-cffi time
gcc --version       # Requires GCC >= 13.2
cmake --version     # Requires CMake >= 3.26
```

The committed parameter headers suffice for these demos; SageMath is
only needed to regenerate them.

## Pin and patch

```bash
git clone --no-checkout https://github.com/lazer-crypto/lazer.git "$lazer_dir" || exit
cd "$lazer_dir" || exit
git checkout --detach e382e584daabfe6e241503be194ee1f9049b15c4 || exit
git submodule update --init --recursive || exit
test "$(git -C src/labrados rev-parse HEAD)" = \
  18b6814bc81ebcdf1c6b7e033fe648d35005937d || exit 1
patch_dir="$experiment_dir/patches"
git -C src/labrados apply --check \
  "$patch_dir/0001-labradoodle-fix-ling-crt-overflow.patch" || exit
git apply --check \
  "$patch_dir/0002-lazer-main-Makefile-enable-FIX_LING_SPLIT.patch" || exit
git -C src/labrados apply \
  "$patch_dir/0001-labradoodle-fix-ling-crt-overflow.patch" || exit
git apply "$patch_dir/0002-lazer-main-Makefile-enable-FIX_LING_SPLIT.patch" || exit
```

The first patch changes the LaBRADOR submodule. The second enables the
fix in LaZer's build. Both are needed to reproduce the patched results.

## Build and smoke-test

```bash
set -o pipefail
make all 2>&1 | tee build.log
```

`make all` builds the LaBRADOR libraries as well as LaZer. The build
downloads dependencies and needs network access. If it stops with
`cannot find third_party/hexl-development/build/hexl/lib64/libhexl.a`,
Ubuntu has installed HEXL under `lib` instead of `lib64`. From the same
checkout, create the missing link and rerun:

```bash
ln -s lib third_party/hexl-development/build/hexl/lib64
make all 2>&1 | tee build.log
```

After a successful build:

```bash
ls -l liblazer.a liblazer.so liblabrador{32,36,38}.so libhash.so
make -C python
export LD_LIBRARY_PATH="$lazer_dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
(cd python/demo && make && python3 demo.py)
```

Set `lazer_dir` and export `LD_LIBRARY_PATH` again in each new shell.
The latter lets the loader find `libhexl_wrapper.so`, a dependency of
`libhash.so`. Aggregation commands run from `$lazer_dir/python/agg_sig`.
A successful proof must print `Pack Verify = True`; process exit zero
alone does not establish verification success.

## Individual Falcon benchmark

The C harness uses Falcon's complete signing and
verification API, independently of LaBRADOR. From the checkout root:

```bash
cd "$lazer_dir" || exit
gcc -O3 -Wall -Wextra -std=c11 -march=native -mtune=native \
  -Ithird_party/Falcon-impl-20211101 "$experiment_dir/bench_falcon_single.c" \
  third_party/Falcon-impl-20211101/{codec,common,falcon,fft,fpr,keygen,rng,shake,sign,vrfy}_static.o \
  -lm -o bench_falcon_single
taskset -c 2 /usr/bin/time -v timeout --kill-after=10s 180s \
  ./bench_falcon_single > falcon-single.jsonl 2> falcon-single-resources.txt
```

CPU 2 matches the recorded runs. Use an available CPU number on other
machines. The harness prints per-round results as JSON lines; resource
usage goes to the separate text file.

## Salted public-input benchmark

The driver gives each signer a distinct
key and 40-byte salt, with a shared 32-byte message. The
C helper computes Falcon's SHAKE256 hash of
`salt || message` and rejection-samples the target polynomial. The driver
adapts the pinned demos in memory and preserves their norm constraints.

The verifier rebuilds the public statement from encoded keys and the
salted message targets, without witness vectors. Its timer covers hashing,
key decoding, statement construction and proof verification. Public-key
preparation is uncached; the process-global commitment key is warm from
proving. The total excludes decoding serialized proofs and parameters,
signer lookup and network transport.

After building LaZer, create a new directory for the helper and results:

```bash
benchmark_dir=$(mktemp -d "$HOME/falcon-public-inputs.XXXXXX") || exit
falcon_dir="$lazer_dir/third_party/Falcon-impl-20211101"
export LD_LIBRARY_PATH="$lazer_dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
gcc -fPIC -shared -O3 -Wall -Wextra -Werror -std=c11 \
  -I"$falcon_dir" "$experiment_dir/bench_falcon_hash.c" \
  "$falcon_dir/common_shared.o" "$falcon_dir/shake_shared.o" \
  -o "$benchmark_dir/libbench_falcon_hash.so" || exit
gcc -O3 -Wall -Wextra -Werror -std=c11 -I"$falcon_dir" \
  "$experiment_dir/test_falcon_hash.c" "$experiment_dir/bench_falcon_hash.c" \
  "$falcon_dir"/*_static.o -lm \
  -o "$benchmark_dir/test_falcon_hash" || exit
"$benchmark_dir/test_falcon_hash" > "$benchmark_dir/hash-validation.json" || exit
python3 "$experiment_dir/run_public_inputs_benchmark.py" \
  --lazer-dir "$lazer_dir" \
  --helper "$benchmark_dir/libbench_falcon_hash.so" \
  --output-dir "$benchmark_dir/results" --trials 10 --cpu 2
```

The validation harness checks the helper against
real Falcon signatures and rejects altered messages and salts. The
runner runs both demos at 500 and 1,000
signers, sequentially on CPU 2, with ten trials per case. Each case's
first trial also checks that changing the message, a salt or the key
assignment invalidates the proof. Logs, source hashes and timing
summaries are saved in `results`; an existing nonempty results directory
is refused.

### Common-salt comparison

To compare individual and shared salts for the original `agg_sig.py`
relation, reuse the same build and hashing helper:

```bash
python3 "$experiment_dir/run_public_inputs_benchmark.py" \
  --lazer-dir "$lazer_dir" \
  --helper "$benchmark_dir/libbench_falcon_hash.so" \
  --output-dir "$benchmark_dir/common-salt" --trials 10 --cpu 2 \
  --demos agg_sig --signers 500 1000 \
  --salt-modes individual common --paired-inputs
```

Each trial uses fresh synthetic keys and a message, shared between its
two salt modes. Fixtures are stored in the output directory. Common-salt
mode keeps one 40-byte salt fixed across all signers and sampling retries.
The verifier hashes the salt and message once, then rebuilds the usual
constraints for every key. The runner checks that paired inputs match and
that altered messages, salts and key assignments are rejected. It also
checks that common-salt mode rejects mixed salts.

This tests aggregation performance with a shared target. The sampler is
still randomized; it does not implement production deterministic signing
or establish security of the modified signer. The Python interpreter must
match the version used to build `_lazer_cffi`; rebuild the binding if it
has changed since LaZer was compiled.
