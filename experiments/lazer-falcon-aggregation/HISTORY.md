> Archived on 2026-10-01 from the experiment README. The full text below
> preserves the measurements, commands and debugging history as recorded.
> Earlier hypotheses and pending steps may be superseded by later runs.
> See the [current summary](README.md) for results and interpretation, and
> [build instructions](BUILD.md) for the prepared main configuration.

---

# LaZer Falcon aggregation: measurement plan

Goal: measure IBM's LaZer implementation of Falcon-512 signature
aggregation under LaBRADOR at Leios committee scale (500 and 1,000
signers), on hardware we choose, to replace the borrowed figures in
PQ-LEIOS §4c with our own. The three numbers that matter are aggregate
size, prover time and, above all, verification time, which the paper
gives only as a ratio to prover time and which PQ-LEIOS §3 budgets at
tens of milliseconds.

This is a measurement of a recorded option, not an endorsement of the
route. PQ-LEIOS §4c lists why it is not ranked first.

Sources:

- Library: [github.com/lazer-crypto/lazer](https://github.com/lazer-crypto/lazer)
  (MIT), with the LaBRADOR submodule
  [github.com/lazer-crypto/labrador](https://github.com/lazer-crypto/labrador)
  (Apache 2.0).
- Paper: Lyubashevsky, Seiler, Steuer, "The LaZer Library", CCS 2024,
  [ePrint 2024/1846](https://eprint.iacr.org/2024/1846). Table 2 reports
  73.5 KB, 0.6 s prover time and 200 MB for 1,024 signatures, and
  72.3 KB, 65 s and 25.5 GB for 100,000, single-threaded on an
  11th-generation Intel Core i7 with AVX-512. Verification is stated as
  about 40% below prover time.

## Hardware

The instance used, and how to reach it and move files, is described in
aws-benchmark-instance.md.

LaZer compiles with `-march=native`, and its LaBRADOR submodule is
written directly in AVX-512 intrinsics, so it must be built and run on
a machine that has them. The requirement is the Ice Lake feature set,
not base AVX-512: 16-bit lane arithmetic (AVX512BW), the VNNI dot
product, VBMI and VBMI2 byte permutes and compress-store, and 512-bit
VAES rounds. Intel Ice Lake or newer and AMD Zen 4 or newer qualify.
Skylake-SP and Cascade Lake servers (AWS c5, m5) do not, and neither do
Intel consumer CPUs from Alder Lake onward, where AVX-512 is fused off.
Suitable AWS instances: c6i, m6i, r6i (Ice Lake), c7i, r7i (Sapphire
Rapids), m7a (Zen 4). The appendix at the end says where the
dependency lives and what porting would take. The demo is
single-threaded and needs about 200 MB at 1,024 signatures, so a
c7i.2xlarge is enough for committee-scale runs; the 100,000-signature
case needs about 26 GB.

Ubuntu 24.04 is assumed below. It ships GCC 13.2 and CMake 3.28, which
meet LaZer's minimums. SageMath is not in its package archive; it is
only needed to regenerate parameter headers (which are committed) and
for one test, so it is skipped.

## 1. Confirm the CPU

```bash
grep -o -m1 'avx512[a-z]*' /proc/cpuinfo | sort -u | tr '\n' ' '; echo
grep -q -m1 ' aes ' /proc/cpuinfo && echo aes-ok
grep -m1 'model name' /proc/cpuinfo
```

The first line should list avx512f, avx512bw and others; the second
should print aes-ok. Record the model name for the write-up.

## 2. Dependencies

```bash
sudo apt update
sudo apt install -y build-essential git cmake make unzip libgmp-dev libmpfr-dev python3 python3-dev python3-pip python3-cffi time
gcc --version | head -1      # need >= 13.2
cmake --version | head -1    # need >= 3.26
```

The LaZer README lists only the toolchain; `unzip` (the build unpacks
bundled Falcon and HEXL archives), `libgmp-dev` and `libmpfr-dev` (linked
by liblazer) are needed as well and were found by trial on 2026-09-28.

## 3. Clone and pin

```bash
git clone https://github.com/lazer-crypto/lazer.git
cd lazer
git submodule update --init --recursive      # pulls lazer-crypto/labrador into src/labrados
git rev-parse HEAD; git -C src/labrados rev-parse HEAD
```

Record both hashes. PQ-LEIOS §4c asks for the implementation revision
to be pinned because of the Akita commitment-map caveat.

## 4. Build the C libraries

```bash
make all 2>&1 | tee build.log
ls -l liblazer.a liblazer.so liblabrador32.so liblabrador36.so liblabrador38.so libhash.so
```

`make all` is required: plain `make` builds only liblazer and skips the
three LaBRADOR libraries the aggregation needs. The build clones
Google's cpu_features and builds Intel HEXL via CMake, so it needs
network access. Expect a few minutes.

On Ubuntu the build stops at `libhash.so` with
`cannot find third_party/hexl-development/build/hexl/lib64/libhexl.a`.
The Makefile hardcodes RHEL's `lib64`; Ubuntu's CMake puts the library
under `lib`. Symlink and rerun:

```bash
ln -s lib third_party/hexl-development/build/hexl/lib64
make all 2>&1 | tee build.log
```

## 5. Build the Python module and smoke-test it

```bash
make -C python
export LD_LIBRARY_PATH="$PWD:$LD_LIBRARY_PATH"   # from the lazer root; needed in every new shell
# or, once, with the absolute path (do not use $PWD in .bashrc):
# echo 'export LD_LIBRARY_PATH="$HOME/lazer:$LD_LIBRARY_PATH"' >> ~/.bashrc
cd python/demo && make && python3 demo.py && cd ../..
```

The cffi build links whichever LaBRADOR libraries it finds next to it,
so step 4 must have produced all three `.so` files. The module embeds
an absolute search path for the libraries it links directly, but
`libhash.so` in turn depends on `libhexl_wrapper.so` and carries no
search path of its own; the loader does not apply the module's path
transitively, so without the `LD_LIBRARY_PATH` line the import fails
with `ImportError: libhexl_wrapper.so: cannot open shared object file`.

## 6. The demo as shipped: 1,024 signatures, one shared key

```bash
cd python/agg_sig
taskset -c 2 /usr/bin/time -v python3 agg_sig.py 2>&1 | tee agg1024.log
```

`taskset` pins to one core, matching the paper's regime; `time -v` gives
peak RSS for the memory column. The script prints key creation, signing,
proof and verification times. The LaBRADOR library reports the proof
size during proving; grep the log for it.

The shipped script signs random targets with a single Falcon key for
all signers (`SAME_KEY=1`), which the authors note does not affect size
or timing.

## 7. Committee-scale runs with distinct keys

```bash
sed -e 's/^sig_num=2\*\*10/sig_num=500/'  -e 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig.py > agg_sig_500.py
sed -e 's/^sig_num=2\*\*10/sig_num=1000/' -e 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig.py > agg_sig_1000.py
taskset -c 2 /usr/bin/time -v python3 agg_sig_500.py  2>&1 | tee agg500.log
taskset -c 2 /usr/bin/time -v python3 agg_sig_1000.py 2>&1 | tee agg1000.log
```

`SAME_KEY=0` generates one Falcon key per signer. The same directory
holds `agg_sig_dec_all.py`, a variant that decomposes the signatures and
lifting quotients and proves exact norm bounds on the resulting pieces.
Run 9 records a 1,024-signature run on the prepared main checkout with
the local fix:

```bash
cd ~/lazer-main/python/agg_sig || exit
export LD_LIBRARY_PATH="$HOME/lazer-main${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
set -o pipefail
taskset -c 2 /usr/bin/time -v timeout --kill-after=10s 900s \
  python3 -u agg_sig_dec_all.py 2>&1 | tee agg1024-dec-all.log
```

The shipped settings use 1,024 signatures and one shared key. Require
`Pack Verify = True`: an exit status of zero alone is insufficient,
since the script ignores the verifier's return value and can also skip
verification when parameter generation fails. The bounds on the pieces
are a different statement from a bound on the original signature;
see Run 9 for the qualification.

For distinct keys, make a copy without changing the shipped source:

```bash
sed 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig_dec_all.py > agg_sig_dec_all_distinct.py
taskset -c 2 /usr/bin/time -v timeout --kill-after=10s 180s \
  python3 -u agg_sig_dec_all_distinct.py 2>&1 | tee agg1024-dec-all-distinct.log
```

Run 10 repeats the distinct-key test ten times at each of 1,000 and
1,024 signatures, then runs 1,024 once without `taskset`. Its saved
script copies record both settings. Removing `taskset` allows any CPU
but does not make the prover or verifier use multiple threads.

## 8. Reproduce the paper's commit

This is the commit the LaZer README names for the CCS 2024 results. It
is not optional after runs 1 to 4: the LaBRADOR code on main is a
rewrite whose history starts on 2026-06-16, and the separate tail
implementation whose check rejects the honest proofs exists only in
the rewrite. At
the paper's commit the submodule is a different repository,
`lattice-dogs/labrador` at `8b6626b2` (September 2024), referenced by
an SSH URL that will not resolve on the instance, so the URL must be
overridden. The demo script also lives at `python/agg_sig.py` there,
defaults to 200 signatures, and builds different LaBRADOR libraries.

```bash
cd ~/lazer
git checkout 10eafeca4cd53ff4fc54193dce904dbd0026fefd
git config submodule.src/labrador.url https://github.com/lattice-dogs/labrador.git
git submodule sync
git submodule update --init --recursive
git -C src/labrador rev-parse HEAD        # expect 8b6626b26afd...
make clean
make all 2>&1 | tee build-10eafeca.log
# -Wmaybe-uninitialized warnings from chihuahua.c are false positives; ignore.
# make clean deleted the HEXL build, so if the log ends with
# "libhexl.a: No such file", HEXL landed in lib/ again:
ln -s lib third_party/hexl-development/build/hexl/lib64 && make all 2>&1 | tee -a build-10eafeca.log
ls -l liblabrador*.so
make -C python
cd python
# The shipped default is 200 signatures, one shared key. The paper-era
# 40-bit modulus rejects 1,024 (Run 5), so measure at 200 first, then
# push to 1,024 on the 48-bit modulus, whose norm budget allows it.
sed -e 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig.py > agg_sig_200_distinct.py
sed -e 's/^sig_num=200/sig_num=1024/' -e 's/LAB_RING_40/LAB_RING_48/' agg_sig.py > agg_sig_1024_q48.py
taskset -c 2 /usr/bin/time -v python3 agg_sig.py 2>&1 | tee agg200-10eafeca.log
for i in $(seq 1 10); do taskset -c 2 python3 agg_sig_200_distinct.py 2>&1 | grep -E "Pack Verify" ; done | tee rate-200-10eafeca.log | sort | uniq -c
taskset -c 2 /usr/bin/time -v python3 agg_sig_1024_q48.py 2>&1 | tee agg1024q48-10eafeca.log
```

The paper-era prover prints its own size line, `Dachshund Pack size:
N KB`, during proving; the Python wrapper prints only timings. The 200
run is the paper-era code at the size it supports, for a like-for-like
comparison with main at 200 (step 10). The loop gives its failure rate
with distinct keys. The 48-bit run is the closest the 2024 code gets to
the paper's 1,024-signature row with exact norms; expect a larger proof
than 73.5 KB. To return to main
afterwards: `git checkout main && git submodule sync && git submodule
update --init --recursive && make clean && make all`.

## 9. C tests, if wanted

```bash
make tests/lazer-test tests/bytes-test && (cd tests && ./lazer-test && ./bytes-test)
```

`make check` as a whole includes a SageMath-driven test and fails
without Sage. If Sage is needed later:
`micromamba create -n sage -c conda-forge sage`.

## 10. If an honest proof fails to verify

Run 2 hit `Pack Verify = False` at 1,000 signers. To separate the
possible causes, from `python/agg_sig` with `LD_LIBRARY_PATH` set:

```bash
# reproducible for this size, or a random event?
taskset -c 2 python3 agg_sig_1000.py 2>&1 | tee agg1000-b.log
# same size with one shared key: is the distinct-key path involved?
sed -e 's/^sig_num=2\*\*10/sig_num=1000/' agg_sig.py > agg_sig_1000_samekey.py
taskset -c 2 python3 agg_sig_1000_samekey.py 2>&1 | tee agg1000-samekey.log
# distinct keys at the size that passed with a shared key
sed -e 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig.py > agg_sig_1024_distinct.py
taskset -c 2 python3 agg_sig_1024_distinct.py 2>&1 | tee agg1024-distinct.log
# neighbours of the failing size
for n in 999 1001; do sed -e "s/^sig_num=2\*\*10/sig_num=$n/" -e 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig.py > agg_sig_$n.py; taskset -c 2 python3 agg_sig_$n.py 2>&1 | tee agg$n.log | grep -E "Pack Verify|ERROR|failed"; done
```

If the repeat passes, the failure is probabilistic and the useful
number is its rate. Twenty runs at 1,000 signers take about five
minutes:

```bash
for i in $(seq 1 10); do taskset -c 2 python3 agg_sig_1000.py 2>&1 | grep -E "Pack Verify =" ; done | tee rate-1000-distinct.log | sort | uniq -c
for i in $(seq 1 10); do taskset -c 2 python3 agg_sig_1000_samekey.py 2>&1 | grep -E "Pack Verify =" ; done | tee rate-1000-shared.log | sort | uniq -c
```

Each loop is about two and a half minutes and prints a pass/fail count
at the end.

Then the step 8 rerun on the paper's commit at 1,000 signers as well
as 1,024, to see whether the failure rate is new.

Main at 200 signatures, for the like-for-like comparison with the
paper's commit (step 8), which cannot go past about 200 on the same
statement. Run in a tree on main, from `python/agg_sig`:

```bash
sed -e 's/^sig_num=2\*\*10/sig_num=200/' agg_sig.py > agg_sig_200.py
sed -e 's/^sig_num=2\*\*10/sig_num=200/' -e 's/^SAME_KEY=1/SAME_KEY=0/' agg_sig.py > agg_sig_200_distinct.py
taskset -c 2 /usr/bin/time -v python3 agg_sig_200.py 2>&1 | tee agg200-main.log
for i in $(seq 1 10); do taskset -c 2 python3 agg_sig_200_distinct.py 2>&1 | grep -E "Pack Verify" ; done | tee rate-200-main.log | sort | uniq -c
```

Switching ~/lazer back to main means a full rebuild, since `make clean`
deletes the HEXL build; a second clone at `~/lazer-main` built once
with steps 3 to 5 avoids rebuilding in both directions. (Done 2026-09-30;
`~/lazer-main` carries the Run 8 fix, see there.)

## 11. Debugging the verification failures

Ordered by cost. The first two are an hour on the instance and are
likely to be decisive; none has been run yet.

1. Reproduce in the seeded C harness, without Falcon or Python.
   `src/labrados/test_dachshund.c` drives the same `dch_pack` path the
   Python demo uses, on synthetic witnesses derived from a 16-byte seed,
   so any failure replays exactly. Its built-in table already goes to
   10,000 witness vectors of 2 polynomials, close to the demo's shape
   at 1,024 signatures (3,072 vectors of 2 polynomials of degree 256,
   one constraint per signature). Print the seed before each case so a
   failing one can be rerun alone.

   ```bash
   cd ~/lazer/src/labrados                       # on main
   make test_dachshund && ./test_dachshund 2>&1 | tee test_dachshund.log
   # then set the arrays in main() to the demo's shape and add a seed print:
   #   r = {3072}, len = {2}, ncnst = {1024}, niter = {20}
   #   for(k=0;k<16;k++) printf("%02x",seed[k]); printf("\n");
   make test_dachshund && ./test_dachshund 2>&1 | tee test_dachshund_3072.log | grep -E "ERROR|^[0-9a-f]{32}$"
   ```

   **Done 2026-09-30, see Run 6.** The shipped harness needed a fix at this
   size (its constraint sampler shifts a 32-bit int by `i/2+1`, undefined
   past about 30 constraints) and its dense constraints cost 30 GB per
   case. The decisive reproduction is instead `test_aggsig_synth.c`, which
   builds the demo's exact statement through `labrados_python.c`:

   ```bash
   cd ~/lazer/src/labrados
   gcc -std=gnu2x -O3 -flto -fwrapv -ffast-math -march=native -mtune=native -DNDEBUG -Wno-unused-function \
     test_aggsig_synth.c aesctr.c comkey.c constraints.c cpucycles.c dachshund.c data.c fips202.c gaussian.c \
     jlproj.c labradoodle.c labrador_core.c labrador_tail.c labrador.c ntt.c pack.c polx.c poly.c polz.c \
     proofsystem.c randombytes.c rejection.c labrados_python.c timing.c lnp.c -o test_aggsig_synth -lm
   ./test_aggsig_synth 20 1000                                        # 20 fresh seeds, 1,000 signers
   ./test_aggsig_synth 1 1000 ebd4c91c765cb072a1848d42d90f92d3        # deterministic failing case, ~9 s, 2.5 GB
   ```

   If this fails at a comparable rate, the bug is in the proof system
   and is reproducible from a seed. If it never fails, look at the
   Python-side statement construction (`labrados_python.c`) and at the
   approximate-norm path the demo uses, which the harness may not.

   **Steps 11.3 and 11.4 done 2026-09-30, see Run 7: root cause is a CRT
   range overflow in `ldd_addcheck_ling` (labradoodle.c:373).** Steps 2,
   5 and 6 are no longer needed; step 7's report is drafted in Run 7.

2. Sanitizers. A failure rate that appears only above a size threshold
   is typical of an out-of-bounds or uninitialised read, and the 2024
   history has a "fix stack overflow for larger parameter sets" commit.
   Valgrind cannot execute AVX-512, so use AddressSanitizer and UBSan.
   Passing `CFLAGS` on the command line replaces the Makefile's flags,
   which also drops `-flto`; that is wanted here.

   ```bash
   cd ~/lazer/src/labrados
   make clean
   make test_dachshund CFLAGS="-std=gnu2x -O1 -g -fwrapv -march=native -fno-omit-frame-pointer -fsanitize=address,undefined"
   ./test_dachshund 2>&1 | tee asan.log
   # the Python demo under the same instrumentation:
   cd ~/lazer && make clean && make all LABRADOR_CFLAGS="-std=gnu2x -O1 -g -fwrapv -march=native -fPIC -fno-omit-frame-pointer -fsanitize=address,undefined" && make -C python
   cd python/agg_sig && LD_PRELOAD=$(gcc -print-file-name=libasan.so) ASAN_OPTIONS=detect_leaks=0 taskset -c 2 python3 agg_sig_1000.py 2>&1 | tee asan-1000.log
   ```

3. Print the residual. In `ldr_tail_check_system()` (`labrador_tail.c`),
   after `check = polxvec_iszero(ev);` add
   `if(!check){ fprintf(stderr,"tail residual\n"); polxvec_print(ev,0,1,1); }`.
   The shape of the nonzero residual classifies the bug: a few
   coefficients at plus or minus the modulus or a power of two means
   wrap-around in a reduction step; a residual that looks uniformly
   random means prover and verifier disagree on the transcript, for
   instance a hash input that depends on the statement size; a residual
   tied to one witness index points at one garbage term.

4. Compare round parameters between a passing and a failing run.
   `proof_statement(..., debug=True)` in the demo prints every round's
   parameters (`dch_pack_params_print`). The statement shape is the same
   in both runs, so the parameters should be identical; if they differ,
   parameter generation is reading the witness norms and one round sits
   at a decomposition edge.

5. Bisect the size. 500 passes and 1,000 fails about 40%. Ten runs
   each at 600, 700, 800 and 900 take a few minutes and show whether
   the rate ramps smoothly, which points at a norm or overflow
   probability, or steps, which points at a parameter regime switching.

6. Make a Python failure replayable. Falcon sampling uses the system
   RNG, so a failing run cannot be rerun as is. Dump the per-signer
   `pk, t, s1, s2, v` coefficient lists with `pickle` when
   `Pack Verify` is false and add a replay path that feeds them to
   `fresh_statement`. Only needed if step 1 does not reproduce.

7. Report upstream. Whatever the outcome, the sizes, rates and logs
   here are a complete bug report for
   [github.com/lazer-crypto/labrador](https://github.com/lazer-crypto/labrador);
   the maintainers know the reduction internals and are the likeliest
   source of a real fix.

The paper-era 48-bit failure is already deterministic and lower
priority, since that path is not one anyone would deploy. Its
per-round log points at the fourth round's garbage part, thirteen
times the predicted norm; the place to look is the garbage
decomposition in `init_proof()` (`labrador.c`, `fg` digits of base
`bg`) against the actual garbage magnitudes, and whether a digit
exceeds the 16-bit coefficient storage.

## Two things the demo's numbers leave out

- **Salts.** The demo hands each signature's hash target to the verifier
  directly (`f_t`), so the proof carries no salts. A certificate over
  standard Falcon must ship each signer's 40-byte salt alongside the
  proof: about 20 KB at 500 signers and 41 KB at 1,024. Add that to the
  printed proof size when comparing against the Leios body cap. Aardal
  et al.'s salted-versus-salt-free gap (93 against 73 KB at 500, 120
  against 80 KB at 1,000) is exactly this term.
- **Statement construction.** The verifier must rebuild the LaBRADOR
  statement from every signer's public key and hash before checking the
  proof. The script does this in `output_statement()` before
  `ver_start`, so the printed verification time excludes it. A fair
  certificate-verification figure should time both; wrap the
  `output_statement()` call in the same timer to get it.

## What to record

For each run: signer count, shared or distinct keys, aggregate size,
signing time, proof time, verification time, peak RSS, and the two
commit hashes and CPU model from steps 1 and 3. Verification time
against the PQ-LEIOS §3 budget is the headline result.

One further check while the tree is open: PQ-LEIOS §4c notes that the
Akita paper found the released LaBRADOR committing with a
truncated-output Ring-SIS map rather than the uniform Module-SIS matrix
its proofs analyse. Look at the commitment setup in `src/labrados`
(`comkey.c` and the constraint setup) and record whether the
aggregation path uses that map.

## Run log

Pins for the run started 2026-09-28 (both were the `main` heads at the
time):

| Repository | Commit | Date | Message |
|---|---|---|---|
| lazer-crypto/lazer | `e382e584daabfe6e241503be194ee1f9049b15c4` | 2026-09-25 | add support for falcon-1024 |
| lazer-crypto/labrador | `18b6814bc81ebcdf1c6b7e033fe648d35005937d` | 2026-09-16 | lnp.c: increase N |

The lazer commit postdates the CCS 2024 paper by two years and its
latest change touches Falcon support, so the step 8 comparison against
commit `10eafeca` is worth doing.

## Results

The arithmetic fix and the Makefile change that enables it are in
[patches/](patches/). The raw logs, `RESULTS.md`, the debug-instrumentation
patch and the seeded C reproduction (`test_aggsig_synth.c`) are retained
locally and are not included in the repository.

Runs 6 to 8 were performed by Claude Code on the benchmark instance.
Paths quoted in those runs, such as `src/labrados/dbg/` and
`~/lazer-main`, refer to that instance.


### Run 1: main (lazer e382e584, labrador 18b6814b), 2026-09-28

Instance: AWS r7i.8xlarge, Intel Xeon Platinum 8488C (Sapphire Rapids,
AWS custom part, 3.2 GHz all-core and 3.8 GHz peak turbo), 32 vCPUs,
256 GiB, Ubuntu 24.04, pinned to one core with taskset.
Shipped `agg_sig.py`: 1,024 signatures, one shared Falcon key, random
targets, before the local fix. The raw log records
the command and timings. Two candidate signatures were rejected by the
norm check and resampled.

| Quantity | Paper Table 2 | This run |
|---|---|---|
| Proof size | 73.5 KB | 110.2 KB (script prints "Estimated proof size") |
| Signing, 1,024 | not stated | 1.35 s |
| Prover time | 0.6 s | 6.44 s |
| Verification | about 0.36 s (40% below prover) | 2.26 s |
| Peak RSS | 200 MB | 2.68 GB |

Every column is worse than the paper by a factor of 1.5 to 13. The
paper does not name its machine; the LaZer README says the package was
tested on an Intel Core i7-11850H (Tiger Lake-H, 2.5 GHz base, 4.8 GHz
single-core turbo), and the companion toolkit paper reports its timings
on a single Tiger Lake-H core. A Sapphire Rapids core at 3.8 GHz peak is
at most about 25% slower per clock-second than that, which does not
explain a tenfold gap, so the difference is in the code between the
paper's commit and today's main. Rerun on commit `10eafeca`
(step 8) pending. Against the PQ-LEIOS §3 budget of tens of
milliseconds, this verification time is about a hundred times over.

### Run 2: main, committee scale, distinct keys, 2026-09-28

Same instance and pins as run 1. `SAME_KEY=0`, so one Falcon key per
signer; `sig_num` set to 500 and 1,000.

| Quantity | 500 signers | 1,000 signers |
|---|---|---|
| Honest proof verifies | yes | **no** |
| Proof size (from parameters) | 112.9 KB | 113.0 KB |
| Key generation | 2.66 s (5.3 ms per key) | 5.35 s |
| Signing | 0.67 s | 1.33 s |
| Prover time | 2.14 s | 6.15 s |
| Verification | 0.86 s | 2.19 s (rejecting) |
| Peak RSS | 881 MB | 2.57 GB |

At 1,000 signers the verifier rejected the honest proof:

```
ERROR in ldr_tail_reduce(): the system check is not satisfied
pack_verify failed (reduction round 10)
Pack Verify = False
```

`Simple Verify = True` on the same run shows the 1,000 Falcon
signatures are valid, so this is a completeness failure inside the
LaBRADOR recursion at its tenth round, not a signature problem. The
runs at 500 and 1,024 signers verified. Whether the failure is
deterministic for this statement size, and whether it depends on the
distinct-key change, is checked in run 3.

At 500 signers the proof is slightly larger than at 1,024 (112.9 KB
against 110.2 KB): the parameter generator picks a recursion structure
per statement, and size is not monotone in signer count. Prover time
and memory scale roughly with signer count. Verification at 0.86 s is
about forty times the PQ-LEIOS §3 budget.

### Run 3: characterizing the verification failure, 2026-09-28

Repeat of the 1,000-signer distinct-key run, same script and pins:
`Pack Verify = True`, proof 113.0 KB, prove 6.10 s, verify 2.17 s.
Three candidate signatures were rejected by the norm check and
resampled (none were in the failing run). So the failure at 1,000
signers is not deterministic for that statement size. The LaBRADOR
prover is randomized and its recursion carries norm slack, so this looks
like a probabilistic completeness failure: an honest proof that the
verifier rejects with some non-negligible probability per attempt. One
failure in the four aggregation runs so far puts that probability in
the percent range, pending a proper count (step 10, failure-rate loop).

For a certificate this is a liveness cost rather than a security one:
the aggregator must verify its own proof before publishing and re-prove
on failure, at 6 s per attempt on this code. Lemur budgets for the same
class of event with a bounded number of aggregation attempts.

The rest of the step 10 block, same session:

| Signers | Keys | Result | Failing round |
|---|---|---|---|
| 1,000 | distinct | fail | 10 |
| 1,000 | shared | pass | |
| 1,024 | distinct | fail | 9 |
| 999 | distinct | pass | |
| 1,001 | distinct | fail | 9 |

Tally at that point: 4 failures in 9, all with distinct keys, which
suggested the key configuration mattered. The rate loops refuted that.

### Run 4: failure rate at 1,000 signers, 2026-09-28

Ten attempts each, same pins:

| Keys | Pass | Fail |
|---|---|---|
| distinct | 6 | 4 |
| shared | 6 | 4 |

Combined with the earlier runs, 1,000-signer aggregation on this code
fails to verify in 8 of 17 attempts with distinct keys and 4 of 13 with
a shared key: about 40% either way. Proof sizes and timings do not
differ between passing and failing attempts, and the rejection is
always the tail reduction's system check at round 9 or 10. This is a
probabilistic completeness failure in the LaBRADOR recursion on current
main, independent of key reuse.

For a certificate the cost is liveness and time: the aggregator must
verify before publishing and re-prove on failure, an expected 1.7
attempts at about 6 s prove plus 2 s verify each on this code. Whether
the paper's commit has the same rate is the step 8 question.

### What the failing check is

The rejection comes from `ldr_tail_check_system()` in
`labrador_tail.c` of the LaBRADOR submodule. After the tail round's
Johnson-Lindenstrauss projection, lifting and amortization steps, the
verifier evaluates an exact ring identity, the sum of the constraint
coefficients times the prover's quadratic garbage terms plus the
amortization terms minus the aggregated constant, and requires it to be
zero. There is no norm slack in that check; for an honest prover it
holds by construction. An honest proof failing it 40% of the time
therefore points to a prover-verifier mismatch in the implementation,
most plausibly arithmetic wrap-around in the tail's small-modulus
representation on some challenge draws, rather than a designed
completeness error. The 2024 code also ends its recursion with a tail
round, but runs it through the same verifier as the other rounds
(`labrador.c`, checks on outer openings, amortized opening and garbage
terms). `labrador_tail.c` and its exact system check exist only in the
rewrite, whose repository history begins on 2026-06-16.


### Run 5: the paper's commit (lazer 10eafeca, labrador 8b6626b2), 2026-09-28

Clean rebuild of the four paper-era LaBRADOR libraries (24, 32, 40 and
48-bit moduli) and liblazer. The `-Wmaybe-uninitialized` warnings from
`chihuahua.c` are false positives: the flagged array is filled by the
call on the previous line.

At 1,024 signatures with one shared key the demo produced no proof:

```
ERROR: Total witness norm too big to support exact l2-norm proof for witness vector 0
...
Trying to Pack Prove
Proof Time:  0.00011505099996611534
Verification Time:  8.740000794205116e-07
Maximum resident set size (kbytes): 75096
```

The statement setup rejected the witness (`dachshund.c:181`), the
prover returned at once and verification was skipped, so the 1.7 s
wall time and 75 MB peak cover key generation and signing only.

Why it fails. The paper-era demo proves all three witness polynomials
per signature, s1, s2 and the lifting quotient v, with exact l2 bounds
over the 40-bit modulus, and the code requires four times the sum of
all witness norms squared to stay below 2^39. The quotient dominates at
roughly 6 x 10^8 per signature, so the budget runs out near 200
signatures. The shipped default is `sig_num=200`, which fits with
little to spare. The paper's Section 6.3 listing shows `sig_num=1024`
with the 40-bit verifier, which this code cannot run; the demo file is
identical from the initial commit (2024-10-13) to the paper commit.
The current main demo reaches 1,024 by proving v's norm only
approximately (`approx_norm_list` with a 2^44 guarantee) over a new
38-bit modulus in the rewritten LaBRADOR. That is a different and
weaker statement, so the paper commit and main cannot be compared at
1,024 on the same statement. The like-for-like comparison is at 200
signatures; the paper-era code can also be pushed to 1,024 on its
48-bit modulus with exact norms, since that budget is 2^47.

Result at 200 signatures, one shared key, pinned to core 2
(`agg200-10eafeca.log`). The proof verified (`Pack Verify= 0`). The
recursion has six pack members; the printed rounds are 4.3 to 5.5 KB
each plus a 16.5 KB final round. Main's Run 1 figures are shown for
scale; the direct comparison is main at 200 (step 10). Both measured
columns use their revision's `agg_sig.py`. Runs 9 and 10 below use
`agg_sig_dec_all.py`, which encodes a different statement.

| | Paper commit, 200 sigs | Paper Table 2, 1,024 | Main `agg_sig.py`, 1,024 (Run 1, unpatched) |
|---|---|---|---|
| Proof size | 60.9 KB | 73.5 KB | 110.2 KB |
| Prove | 0.132 s | 0.6 s | 6.44 s |
| Verify | 0.064 s | about 0.4 s (stated as 40% below prove) | 2.26 s |
| Peak RSS | 75 MB | 200 MB | 2.68 GB |
| Signature and statement preparation, 200 or 1,024 sigs | 0.33 s | not stated | 1.35 s |

The 2024 code is consistent with the paper. LaBRADOR proof size grows
polylogarithmically in the witness, so 61 KB at 200 against 73.5 KB at
1,024 fits; prover time is close to linear in signatures, and 0.132 s
scaled by five is 0.66 s against the paper's 0.6 s; verification is
48% of proving time against the paper's "about 40% below". Against
that baseline, main at 1,024 is roughly ten times slower to prove and
verify and uses thirteen times the memory, before counting the
verification failures. Whether main is also slower at 200 is the
step 10 comparison.

Distinct keys at 200, ten runs (`rate-200-10eafeca.log`): ten of ten
verified. With the shared-key run that is eleven of eleven for the 2024
code in its documented configuration, against about 60% for main at
1,000 (Run 4).

1,024 signatures on the 48-bit modulus, one shared key
(`agg1024q48-10eafeca.log`): the prover produced a proof and the
verifier rejected it.

| | Paper commit, 1,024 sigs, 48-bit modulus |
|---|---|
| Proof size | 78.0 KB, four pack members |
| Prove | 0.655 s |
| Verify | 0.346 s, then rejected |
| Peak RSS | 333 MB |
| Signing | 1.81 s |

```
ERROR in verify(): Aggregated dot-product constraint doesn't hold
Pack Verify= 115
```

The rejected check is the exact identity `sum a_ij g_ij + sum h_ii = b`
in `verify()` (`labrador.c`), the same identity that main's tail check
rejects. The return code decodes as 5 from `verify()`, plus 100 for
the final statement, plus 10 from the pack wrapper: every reduction
round passed and the identity failed on the tail statement, exactly
where main fails. The per-round log also shows the prover's own
accounting break: in the fourth round one witness part came out at
160,571 against a predicted total of 12,182, thirteen times over,
whereas in the 200-signature run every part stayed under its
prediction. Size and timing are otherwise in line with Table 2 (78 KB,
0.66 s at a larger modulus against 73.5 KB, 0.6 s).

To separate modulus from size, five runs each at 1,024 and at 200 on
the 48-bit modulus (`rate-1024q48-10eafeca.log`,
`rate-200q48-10eafeca.log`):

```bash
for i in $(seq 1 5); do taskset -c 2 python3 agg_sig_1024_q48.py 2>&1 | grep -E "Pack Verify=|ERROR in verify" ; done | tee rate-1024q48-10eafeca.log | sort | uniq -c
sed -e 's/LAB_RING_40/LAB_RING_48/' agg_sig.py > agg_sig_200_q48.py
for i in $(seq 1 5); do taskset -c 2 python3 agg_sig_200_q48.py 2>&1 | grep -E "Pack Verify=|ERROR in verify" ; done | tee rate-200q48-10eafeca.log | sort | uniq -c
```

Both fail five of five with the same message and return code. The
48-bit modulus path never verifies at any size, so the 1,024 result
says nothing about scale: that path was never exercised by the paper's
demo and is broken outright. This is a different defect from main's,
which is probabilistic and size-dependent (500 passes, 1,000 fails
about 40%); the two share only the check they trip.

Conclusion of Run 5. The paper's 1,024-signature row cannot be
reproduced from the public 2024 code in any configuration: the 40-bit
modulus refuses the statement on norm grounds above about 200
signatures, and the 48-bit modulus produces proofs that never verify.
The 2024 code is sound where the paper used it, 40-bit and 200
signatures, eleven of eleven. Current main reaches 1,024 only by
weakening the statement (approximate norm on the lifting quotient), and
there it is ten times slower, uses thirteen times the memory, and
rejects about 40% of its own honest proofs at 1,000 signers.

### Run 6: step 11.1, seeded C reproduction, 2026-09-30

Same instance. Tree on the paper's commit; the LaBRADOR rewrite
(`lazer-crypto/labrador` 18b6814b, the `main` pin) is the leftover
checkout in `src/labrados`, built with gcc 13.3 since the instance has
no clang (`make ... CC=gcc`). Three harnesses were run, all pinned to one
core each, several in parallel.

**Shipped `test_dachshund` table.** All 8 rows (up to 10,000 witness
vectors, every norm-type mix, plain and packed, linear and quadratic)
passed with zero errors in 14 minutes at 2 GB. Nothing in the shipped
table is at the demo's scale in the way that matters.

**`test_dachshund_3072`**, the shipped harness reshaped as step 11.1
says: r=3,072 vectors of 2 polynomials (N=256, so Falcon-512 fits in 2),
the first 1,024 approximate-norm and the rest exact, 1,024 constraint
pairs, a fresh 16-byte seed printed before each case. Two findings on
the harness itself: `sparsecnst_sample` is called with rank
`MIN(1<<(i/2+1), 2048/N)`, undefined for `i/2+1 >= 32`, which turns
into a negative allocation and "Not enough memory" at once; patched to
cap the shift. And its constraints are dense over all 6,144 witness
polynomials, so one case takes 30 GB and about a minute, and the
process grows by 10 GB per case, so the 20-seed loop was stopped after 9
cases (it would have exceeded the machine). Result: 1 failure in 9
seeds, at reduction round 13, the same tail system check. But the
failing seed did not fail again in 11 replays: plain, under
`MALLOC_PERTURB_`, with `-ftrivial-auto-var-init=zero` and `=pattern`.
That harness is not deterministic in its seed for a reason not chased,
because the next harness is.

**`test_aggsig_synth`** (new, `src/labrados/test_aggsig_synth.c`)
builds the demo's statement byte-for-byte the way `agg_sig.py` on main
does, through the same `py_init_statement` / `py_set_witness_vector` /
`py_append_constraint` / `py_gen_params` / `py_prove` / `py_verify`
calls, with the wrapper's approx-first witness permutation, the demo's
norm bounds (17,017,363 for each signature half, 936,183,752 with a
2^44 guarantee for the lifting quotient) and one full-rank constraint
`pk*s2 + s1 + q*v = t` per signature. The only difference from the demo
is the witness source: s1, s2 are gaussian with Falcon-512's sigma and
pk, t are uniform mod 12,289, all from a splitmix64 stream seeded by the
16-byte seed, with the same norm rejection the demo applies (2 of 1,000
rejected, like the demo). No Falcon, no Python, no system randomness.
Its output matches the demo's: "Estimated proof size: 113.00KB" at
1,000 signers, 8.9 s wall for setup, proving and verifying, 2.5 GB peak.

| Signers | Cases | Pass | Fail | Failing round |
|---|---|---|---|---|
| 500 | 10 | 10 | 0 | |
| 1,000 | 21 | 12 | 9 | 10, every time |

Failure rate at 1,000 is 43%, against 40% for the Python demo (Run 4),
and 500 passes as in Run 2. The failure is deterministic in the seed:
seed `ebd4c91c765cb072a1848d42d90f92d3` failed in 13 of 13 runs, 6 of
them in parallel with ASLR on and 6 with ASLR off (`setarch x86_64 -R`),
always at round 10. Other failing seeds, all at 1,000 signers and round
10: `b6bbec86ef0f73281e7c0a95ac3d6d96`, `27c6bd45c0ae0fc9a01500f715d00307`,
`a812ca7dcb42d53e2c99ce574b88d6f5`, `0668dcbde4e476abde4a51fef1bee399`,
`e14c74763c4a74d4f4e8289e7348f99c`, `0294508998784fab211dde65caccbc85`,
`852ecaec13334103218342eec9de848d`, `6cf986ac563f7199378e88d584c0493b`.

Conclusion of step 11.1: the bug is in the LaBRADOR library, not in
Falcon, the Python wrapper or the demo's statement construction, and it
replays exactly from a 16-byte seed in a 9-second C program. Steps 11.3
(print the tail residual) and 11.4 (compare round parameters between a
passing and a failing seed) can now be run on `ebd4c91c...` against any
passing seed from `par/rate1000-*.log`; step 11.2 (sanitizers) is
cheaper too, since the case is 2.5 GB rather than 30. Logs:
`src/labrados/test_dachshund.log`, `test_dachshund_3072.log`,
`replay-*.log`, `perturb-*.log`, `autoinit-*.log`, and `par/`.

### Run 7: steps 11.3 and 11.4, root cause found, 2026-09-30

All on the deterministic case from Run 6 (`test_aggsig_synth`, seed
`ebd4c91c765cb072a1848d42d90f92d3`, 1,000 signers) against a passing
seed (`274f63eecadc3cb60059b6320e1e306e`), on the LaBRADOR rewrite at
18b6814b. Every instrumentation below is under `#ifdef TAIL_DEBUG` and
saved as `src/labrados/dbg/labrados-18b6814b-debug-instrumentation.patch`.

**Step 11.4, round parameters.** Byte-identical between the passing and
failing seed (`dbg/pass-274f.log` against `dbg/fail-ebd4.log`, only the
seed and rejection-count lines differ). Parameter generation is not
involved.

**Step 11.3, tail residual.** All 256 coefficients nonzero, 29 to 37
bits, no structure (`dbg/fail-ebd4.log`). By the classification in
step 11.3 that is a prover/verifier disagreement, not a wrap-around in
the tail itself.

**Where the disagreement starts.** Per-round checkpoints in
`pack_prove` / `pack_verify` (transcript hash `h` after every round,
and on the prover side `verify(ost, owt)`, the library's own exact check
of its output statement against its output witness):

- Prover and verifier hashes agree at every round, 0 to 10, on both
  seeds. The transcript is not the problem.
- Passing seed: `verify(ost, owt) = 1` after every round.
- Failing seed: round 0 (Dachshund) is consistent; from **round 1**, the
  first LaBRADOR round, the prover's own output statement is not
  satisfied by the prover's own output witness. The failing constraint
  is Rq sparse constraint 1 of 3, the **linear-garbage check** (3 parts:
  z0, z1, h). Every later round inherits it through its aggregated
  system constraint, and the tail is simply the first place an exact
  identity is checked. Re-evaluating that constraint in exact 128-bit
  integer arithmetic from the stored witness gives the same nonzero
  residual (`EXACTDBG`), so the checker is right and the statement is
  wrong.

**Which value is wrong.** Round 1 is a labradoodle round (`ldd_prove`,
`labradoodle.c`), not `ldr_prove`. Exact-arithmetic shadows were added
to the lazy CRT primitives (`polxvec_mul_add`, `polxvec_mul`,
`polxvec_sprod[_add]`, `polxvec_scale[_add]`, `polx_mul[_add]`),
active during round 1 only, comparing each result with a 128-bit
recomputation from the same inputs. Passing seed: 0 mismatches.
Failing seed: mismatches only in `polxvec_mul_add`, all from one call
site, each a single coefficient off by the same constant,
**80,627,797,136** (`dbg/fail-ebd4-shadow.log`):

```
polxvec_mul_add      polx.c:803
ldd_addcheck_ling    labradoodle.c:373
ldd_addchecks        labradoodle.c:531
ldd_prove            labradoodle.c:883
```

That is the line

```c
polxvec_mul_add(c->lin->phi[0], acc2, jlmat_agg[k]);
polxvec_refresh(c->lin->phi[0]); // acc2 in LOGQ bits, jlmat_agg in 40 bits
```

which adds the Johnson-Lindenstrauss contribution to the linear-garbage
constraint. `polx` arithmetic is a residue-number system over six
primes (7681, 10753, 11777, 12289, 13313, 15361), product
P = 2^81.02, so an unreduced intermediate must stay below P/2 = 2^80.
Here a 256-coefficient polynomial product of a 38-bit value (`acc2`,
refreshed mod Q) by a 40-bit one (`jlmat_agg`, sums of 256 signed
challenge values, never reduced mod Q) is about 2^81 in the typical case
and up to 2^85 in the worst. When a coefficient's true value crosses
P/2 the lift wraps by exactly P, and **P mod Q = 80,627,797,136**, the
observed constant. The library's own width bookkeeping knows this: built
without `-DNDEBUG`, `assert(width <= MAXWIDTH)` in `polxvec_mul_add`
(polx.c:639) fires on the passing seed as well as the failing one; the
shipped Makefile compiles the asserts out.

The corrupted constraint is computed identically by prover and verifier
(same inputs, same code), which is why the hashes agree and why no norm
check catches it; only the tail's exact identity does. The per-coefficient
probability is small, and the number of exposed coefficients grows with
the statement, hence 500 signers passing and 1,000 failing about 40%.

**Confirmation.** Under `-DFIX_LING_EXACT` that one multiply-accumulate is
done in exact integer arithmetic mod Q (a validation hack, O(N^2), not
a proposed patch). With it, and the shadows still on:

| Run | Result |
|---|---|
| the 9 failing seeds from Run 6 | 9 of 9 verify |
| 20 fresh seeds, 1,000 signers | 20 of 20 verify, 0 shadow mismatches |

Logs in `src/labrados/fix/`.

**Not done, and why.** Step 11.2 (sanitizers): not needed, the defect
is arithmetic range, not memory. Step 11.5 (size bisection) and 11.6
(Python replay): superseded by the seeded C case. Step 11.7 (report
upstream): the report is below, not yet sent.

**What the fix should be** (upstream's call): reduce `jlmat_agg` mod Q
before use and split the product so no unreduced sum exceeds 2^80, for
instance two limbs of about 20 bits with a refresh between, or do this
one accumulation in `polz`; and turn the `MAXWIDTH` asserts into checks
that survive `-DNDEBUG`, since they would have caught this on every run.
The other `polxvec_mul_add` call sites were shadow-clean on these
statements, but the width asserts should be re-enabled once and run over
the demos to see whether any other site is over capacity.

**Unexplained, left as is.** The reshaped `test_dachshund_3072` failure
(Run 6) did not replay from its seed in 11 tries. That harness uses
dense constraints and a different code path; it was not pursued once
the faithful harness reproduced deterministically.

**Draft upstream report** (for github.com/lazer-crypto/labrador, commit
18b6814b):

> Honest LaBRADOR pack proofs fail verification with ~40% probability at
> the tail system check (`ldr_tail_check_system`) for the aggregate
> signature statement at 1,000 Falcon-512 signatures (LOGQ=38), and never
> at 500. Deterministic C reproduction attached (`test_aggsig_synth.c`,
> builds the demo statement through `labrados_python.c` with seeded
> synthetic witnesses; seed `ebd4c91c765cb072a1848d42d90f92d3` fails
> every time, 9 s, 2.5 GB). Cause: in `ldd_addcheck_ling`
> (labradoodle.c:373) `polxvec_mul_add(c->lin->phi[0], acc2, jlmat_agg[k])`
> multiplies a 38-bit by a 40-bit polynomial over N=256 in the 6-prime
> CRT ring (P = 2^81); coefficients exceed P/2 and wrap by P, leaving the
> linear-garbage constraint off by P mod Q = 80627797136 on isolated
> coefficients. Prover and verifier compute the same wrong constraint, so
> only the tail's exact identity detects it. The `MAXWIDTH` assert in
> `polxvec_mul_add` fires on every run when built without `-DNDEBUG`.
> Replacing that one operation with exact arithmetic makes 29 of 29
> previously failing or fresh cases verify.

### Run 8: benchmark redone on main with the fix, 2026-09-30

Setup: a second clone `~/lazer-main` on `main` (lazer e382e584,
labrador 18b6814b, the Run 1 pins) with the local fix applied and
enabled: `FIX_LING_SPLIT` in `src/labrados/labradoodle.c` and
`LABRADOR_CFLAGS += -DFIX_LING_SPLIT` in its Makefile. The fix (patch:
`~/lazer/src/labrados/dbg/labrador-18b6814b-fix-ling-split.patch`, 61
lines) reduces `jlmat_agg[k]` mod Q, splits each coefficient into
lo + 2^20 hi, and does the multiply-accumulate in two steps with a
refresh in between, so no unreduced intermediate exceeds about 2^65
against the 2^80 limit. It is not the hack from Run 7: it keeps the
NTT-based multiply and was shadow-checked exact on the failing seed.
Same instance as Runs 1 to 7, `taskset -c 2`, `/usr/bin/time -v`, the
Run 2 recipes (`SAME_KEY=0`, `sig_num` 500 and 1,000) plus the shipped
1,024 shared-key demo; each timed once concurrently with the loops and
once alone (`agg*-fix-seq.log`, quoted below; the concurrent numbers
are within 3%).

| Quantity | 500 distinct | 1,000 distinct | 1,024 shared | Run 2 / Run 1 (unfixed) |
|---|---|---|---|---|
| Honest proof verifies | yes | **yes** | yes | yes / no / yes |
| Proof size | 112.93 KB | 113.00 KB | 110.22 KB | same |
| Key generation | 2.64 s | 5.34 s | | 2.66 s / 5.35 s |
| Signing | 0.67 s | 1.34 s | 1.36 s | 0.67 / 1.33 / 1.35 s |
| Prover | 2.42 s | 6.96 s | 7.20 s | 2.14 / 6.15 / 6.44 s |
| Verification | 1.01 s | 2.54 s | 2.57 s | 0.86 / 2.19 / 2.26 s |
| Peak RSS | 890 MB | 2.59 GB | 2.70 GB | 881 MB / 2.57 GB / 2.68 GB |

Failure rate, 10 runs each, distinct keys (`rate-1000-fix.log`,
`rate-500-fix.log`): **10 of 10 verify at 1,000 and 10 of 10 at 500**,
against 6 of 10 at 1,000 in Run 4. Together with the C harness
(29 of 29 at 1,000 and 10 of 10 at 500 with the same fix, Run 7 and
`src/labrados/fix/split-*.log`), the completeness failure is gone.

Cost of the fix: prover unchanged within noise (the C harness gives
2.6 s against 2.6 s at 500 and 7.0 s against 7.2 s at 1,000, three runs
each, `fix/timing-compare.log`); verifier about 0.05 s slower at 500
and 0.25 s at 1,000, about 10%, from the unoptimized split (two
extra conversions through `polz` and a second multiply per lifting).
The prover figures above are 5 to 13% above Runs 1 and 2; the C
comparison attributes none of that to the fix, so it is run-to-run and
machine-state variation on a shared instance.

What this changes for PQ-LEIOS §4c. The liveness cost from Run 4 (an
expected 1.7 proving attempts) disappears; the aggregator no longer
needs to verify its own proof before publishing. Nothing else moves:
verification of a 1,000-signer certificate on main is still about
2.5 s on one Sapphire Rapids core, plus statement construction, about a
hundred times the §3 budget, and about six times the paper-era code's
0.35 s at 1,024 on the 48-bit modulus (Run 5, which itself did not
verify). The 10x gap between main and the paper's commit is a property
of the redesigned proof system on main, not of this bug.

Status of the fix: local only. It is the obvious repair, not
necessarily upstream's; the draft report in Run 7 should go to
lazer-crypto/labrador with the patch attached. Until upstream ships a
fix, any main-based measurement should say "main + FIX_LING_SPLIT".

### Run 9: decomposed demo on main with the fix, 2026-10-01

The shipped `agg_sig_dec_all.py` produced a proof that verified for
1,024 signatures with one shared key. Same AWS r7i.8xlarge as Run 8,
Intel Xeon Platinum 8488C, pinned to CPU 2. The prepared `~/lazer-main`
checkout is LaZer `e382e584` with LaBRADOR `18b6814b` and
`FIX_LING_SPLIT` enabled. No source or build changes were needed.
The full log records
both revisions and SHA-256 hashes of the script and `liblabrador38.so`.

| Quantity | 1,024 signatures, shared key |
|---|---|
| Proof verification | `Pack Verify = True`, one run |
| Estimated proof size | 108.15 KiB |
| Key creation | 0.00589 s |
| Signature creation, script timer | 4.30 s |
| Parameter generation and proving | 2.74 s |
| Verification | 1.16 s |
| Total elapsed time | 8.31 s |
| Peak resident memory | 1,248,392 KiB, about 1.19 GiB |
| Exit status | 0 |

The script rejected and resampled one candidate whose decomposed
signature pieces exceeded their bounds. Its `Simple Verify = True`
line checks the supplied witness; the later `Pack Verify = True`
checks the generated proof. The size is the library's estimate,
not a measured serialized proof. Its printed `KB` value divides the
estimated bit count by 8,192, so the unit above is KiB. The proof timer
includes parameter generation, while statement construction is outside
the proof and verification timers.

This is a different statement from the `agg_sig.py` runs.
`agg_sig_dec_all.py` proves exact norm bounds on decomposed signature
and lifting pieces. Its Python sampler also checks the original
combined Falcon signature norm, but that check is not part of the
proof statement. This run establishes that the encoded statement can
be proved and verified; it does not establish that the proof enforces
the original Falcon norm limit. One run also gives no failure-rate
estimate.

The earlier Run 5 wording that main reaches 1,024 only with approximate
lifting norms is too broad. Main includes this alternative encoding,
which runs at that size with exact bounds on its pieces. In
`agg_sig.py`, the looser bound applies to the auxiliary lifting
quotient; the two signature-half bounds remain exact, and the quotient
bound still prevents wraparound of the Falcon equation.

### Run 10: decomposed demo with distinct keys, 2026-10-01

With `SAME_KEY=0`, every trial produced `Pack Verify = True`: ten at
1,000 signatures, ten at 1,024, and one further 1,024-signature trial
without CPU affinity restrictions. All exited with status zero.
The machine, revisions and patched library are the same as Run 9:
LaZer `e382e584`, LaBRADOR `18b6814b`, main + `FIX_LING_SPLIT`.
Only `SAME_KEY` and `sig_num` were changed in separate script copies;
the shipped source was left untouched. Trials ran sequentially, with
a 180-second timeout each.

The raw logs and script copies,
metadata and
per-trial summary
record the settings and results. SHA-256 hashes of all 25 copied files
matched the AWS originals.

| Quantity | 1,000 distinct keys, CPU 2 | 1,024 distinct keys, CPU 2 | 1,024 distinct keys, unrestricted |
|---|---|---|---|
| Proofs verified / trials | 10 / 10 | 10 / 10 | 1 / 1 |
| Estimated proof size, every trial | 108.15 KiB | 108.15 KiB | 108.15 KiB |
| Key creation | 5.46 s | 5.57 s | 5.58 s |
| Signature creation, script timer | 4.21 s | 4.31 s | 4.32 s |
| Parameter generation and proving | 2.72 s | 2.79 s | 2.74 s |
| Verification | 1.16 s | 1.19 s | 1.16 s |
| Highest peak resident memory | 1.183 GiB | 1.208 GiB | 1.208 GiB |
| CPU usage reported by `time -v`, every trial | 99% | 99% | 99% |

Times are medians for the pinned groups and a single observation for
the unrestricted run. Proving ranged from 2.709 to 2.747 s at 1,000
and 2.773 to 2.796 s at 1,024. Verification ranged from 1.144 to
1.168 s and 1.179 to 1.227 s respectively. The size and statement
qualifications in Run 9 still apply. These samples do not establish a
zero failure probability.

The prover and verifier execute sequentially in this implementation.
They use AVX-512 vector instructions within a thread; no parallel
proving or verification path was found in the demo, its wrapper or
the LaBRADOR source. The unrestricted process could use any of the
32 vCPUs, but its 99% CPU usage corresponds to about one CPU in use.
Its timings are close to the pinned measurements; one unrestricted
trial is insufficient to estimate a timing difference. Using the
other cores for independent proofs can improve throughput, but does
not shorten a single proof in this implementation. Pinning preserves
comparability with the paper and the earlier measurements.

The historical failures were not confined to distinct keys. Run 4
records four failures in ten trials for each of shared and distinct
keys at 1,000 signatures. Those tests used the unpatched `agg_sig.py`;
this run uses the decomposed demo and the local fix, so it is not a
controlled comparison of the key setting alone.

### Run 11: individual Falcon-512 signing and verification, 2026-10-01

The standalone C harness measures complete
Falcon-512 signatures over 32-byte messages on the same AWS
r7i.8xlarge, Intel Xeon Platinum 8488C, pinned to CPU 2. It links the
existing Falcon objects from LaZer `e382e584`, built with native
floating point, AVX2 and FMA. LaBRADOR and its local fix are not used
by this harness. The [Falcon API](https://falcon-sign.info/impl/falcon.h.html)
calls are `falcon_sign_dyn` and `falcon_verify`, using the compressed
signature format. Signing includes private-key decoding, the random
40-byte salt, message hashing and signature encoding. It does not use
a pre-expanded private key. Verification includes key and signature
decoding, hashing and the signature checks.

| Operation | Time per operation | Range across ten batch means |
|---|---|---|
| Sign | 170.90 µs (0.171 ms) | 170.42–171.58 µs |
| Verify | 25.82 µs (0.0258 ms) | 25.79–25.93 µs |
| Generate a key pair | 5.14 ms | One batch of 100 keys |

Signing and verification figures are medians of ten batch means.
Each round signs 1,000 fresh messages using 100 distinct keys, then
verifies those signatures ten times, one signature per API call.
The timed totals are 10,000 signatures and 100,000 verifications.
An initial 1,000 signatures and 1,000 verifications warm the code and
data before measurement. This is a warm-cache baseline; the figures
are not percentiles of individual-call latency. Key generation is
reported separately as the mean of 100 operations. Buffer allocation,
initial seeding from the operating system and message generation are
outside the signing and verification timers; random salt generation
from the seeded generator remains inside signing.

Every timed verification succeeded. Outside the timers, all 10,000
signatures were also checked against modified messages and rejected.
Encoded signatures averaged 655.08 bytes, ranging from 648 to 663
bytes, including the salt. The process exited successfully, used 99%
CPU and peaked at 2,944 KiB resident memory. The
raw results,
summary and
metadata
record the measurements, build command and hashes of the source and
linked objects.

To reproduce on the prepared instance, place the linked harness in
`~/lazer-main` and run:

```bash
cd ~/lazer-main || exit
gcc -O3 -Wall -Wextra -std=c11 -march=native -mtune=native \
  -Ithird_party/Falcon-impl-20211101 bench_falcon_single.c \
  third_party/Falcon-impl-20211101/{codec,common,falcon,fft,fpr,keygen,rng,shake,sign,vrfy}_static.o \
  -lm -o bench_falcon_single
taskset -c 2 /usr/bin/time -v timeout --kill-after=10s 180s \
  ./bench_falcon_single > falcon-single.jsonl 2> falcon-single-resources.txt
```

These timings explain why dividing the aggregation demo's signature
creation time by its signer count gives a different result. That
Python timer includes polynomial lifting, quotient calculation,
decomposition and proof-statement construction, as well as preimage
sampling. It also omits ordinary message/salt hashing and signature
serialization. It measures preparation for aggregation rather than
the standalone signing operation measured here.

## Appendix: where the AVX-512 requirement lives

Checked on 2026-09-28 against lazer 3330e48 (one commit after the
pinned e382e584) and labrador 18b6814b. LaZer has two layers, and only
one of them is tied to AVX-512.

The lazer core library (`liblazer`) builds portably. `config.h` has a
`TARGET_GENERIC` switch; the only x86-specific code under
`TARGET_AMD64` is the AES-NI counter-mode generator in
`src/aes256ctr-amd64.c`, and the generator can be switched to SHAKE128.
The bundled Falcon reference code uses AVX2 only when the compiler
advertises it and falls back to plain C otherwise. Intel HEXL, used for
NTTs, selects AVX-512 kernels at run time and ships a native C++
fallback. The Ajtai `lattice-hash` module on this side is also
intrinsics-only, with no guard.

The LaBRADOR submodule (`src/labrados`), which builds and checks the
aggregation proof, is AVX-512 only, as its README states. This is
structural rather than a matter of build flags:

- The polynomial type in `data.h` is a union of `__m512i` vectors over
  16-bit coefficients, and every arithmetic loop walks `N/32` vectors,
  32 lanes at a time. The Python-facing headers in lazer
  (`labrador32_py.h` and siblings) repeat the same union.
- `ntt.c`, `poly.c`, `polz.c`, `jlproj.c` and `aesctr.c` are written
  directly in intrinsics. There is no scalar branch behind an `#ifdef`;
  the only reference code is a schoolbook multiply in `test_poly.c`.
- It uses more than base AVX-512: 16-bit lane arithmetic (AVX512BW),
  `_mm512_dpwssd_epi32` (VNNI) in the multiplier,
  `_mm512_permutex2var_epi8` and `_mm512_permutexvar_epi8` (VBMI),
  `_mm512_mask_compressstoreu_epi16` (VBMI2), and
  `_mm512_aesenc_epi128` (VAES) in the counter-mode generator.

| LaBRADOR arithmetic layer, five files | |
|---|---|
| Intrinsic call sites | about 1,500 |
| Distinct intrinsics | about 100 |
| Functions | about 200 |
| Lines | about 5,000 |
| Loops over `N/32` vectors | 88 |

The paper's commit (10eafeca, with the lattice-dogs/labrador
submodule) states the same requirement in its README.

What running it on other hardware would take, cheapest first:

1. Intel SDE, no code change. Build with `-march=icelake-server` in
   place of `-march=native` and run under
   `sde64 -icx -- python3 agg_sig.py`. SDE emulates AVX-512 on any x86
   at roughly 10 to 50 times slowdown, so it is usable for debugging
   the tail check at small signer counts on a laptop and useless for
   timing.
2. SIMDe shim, days of work. Replace `#include <immintrin.h>` in the
   five files and their headers with SIMDe's AVX-512 header under
   native aliases and compile with `-mavx2`. SIMDe covers the families
   used except the 512-bit VAES rounds, which are confined to
   `aesctr.c` and can drop to 128-bit AES-NI. Expect two to five times
   slower than native, so numbers would not be comparable to the paper.
3. A scalar rewrite of the arithmetic layer, weeks of work; worth it
   only as a reference implementation.

For PQ-LEIOS the point is not the benchmark machine but the verifier:
every node checks a Leios certificate, and stake pools run on AMD Zen
3, Graviton and consumer Intel, where this code neither builds nor
runs. A portable LaBRADOR implementation does not exist.


## Further measurements

### Run 12: decomposed demo at 500 distinct signers, 2026-10-01

To complete the 500- and 1,000-signer comparison, `agg_sig_dec_all.py`
was run ten times with `SAME_KEY=0` and `sig_num=500`. Same AWS machine,
CPU 2, LaZer `e382e584`, LaBRADOR `18b6814b` and `FIX_LING_SPLIT` build
as Run 10. The original script and library hashes matched Run 10.
Only the two settings changed in a separate script copy. Trials ran
sequentially with a 180-second timeout each.

Every trial printed `Pack Verify = True` and exited successfully.
Estimated proof size was 107.08 KiB throughout. Median parameter
generation and proving time was 1.463 s (range 1.456–1.477 s);
median verification was 0.691 s (range 0.688–0.712 s). Median key
creation was 2.73 s and signature/statement preparation 2.10 s.
Highest peak resident memory was 658,464 KiB, about 0.628 GiB.
The statement and timing qualifications in Runs 9 and 10 still apply.

Raw logs and the script copy,
metadata and
per-trial results
record the complete measurement.

### Run 13: real salted targets and verifier reconstruction, 2026-10-02

The new driver adapts both pinned demos
in memory. It replaces the shared synthetic target with Falcon's
SHAKE256 hash-to-point of a 40-byte salt followed by a shared 32-byte
message. Each signer has a distinct key. Salts are fresh on each
sampling attempt, and the accepted salt is retained. The sampler,
rejection conditions and proof norm constraints remain those of each
upstream demo.

The verifier starts from encoded public keys, salts and the message.
It recomputes the targets and creates a separate statement with
`append_statement`, supplying no witness vectors. The timer covers
hashing, decoding and lifting keys, target conversion and lifting,
constraint construction, and the proof check. Key preparation is
uncached; the process-global commitment key remains warm from proving.
Serialized proof/parameter decoding, signer lookup and network transport
are excluded. The hash stage includes Python-to-C calls and output
buffer allocation. Proving still includes parameter generation.

LaZer `e382e584`, LaBRADOR `18b6814b`, and the local `FIX_LING_SPLIT`
build ran on the same r7i.8xlarge, CPU 2. Forty fresh child processes
ran sequentially, ten per case, with the first case rotated between
trials. All completed and verified. Medians:

| Demo | Signers | Estimated proof | Prove | Hash | Build statement | Check proof | Total verify |
|---|---:|---:|---:|---:|---:|---:|---:|
| `agg_sig.py` | 500 | 112.93 KiB | 2.44 s | 6.69 ms | 232 ms | 1.06 s | 1.30 s |
| `agg_sig.py` | 1,000 | 113.00 KiB | 6.89 s | 13.05 ms | 466 ms | 2.53 s | 3.01 s |
| `agg_sig_dec_all.py` | 500 | 107.08 KiB | 1.59 s | 6.67 ms | 676 ms | 0.78 s | 1.46 s |
| `agg_sig_dec_all.py` | 1,000 | 108.15 KiB | 2.96 s | 14.29 ms | 1,357 ms | 1.28 s | 2.65 s |

Total verification ranges were 1.258–1.305 s and 2.952–3.077 s for
the original demo at 500 and 1,000 signers, and 1.444–1.465 s and
2.638–2.675 s for the decomposed demo. Proof estimates were constant
within each case and still exclude salts and framing.

Each case's first trial also rebuilt statements after changing the
message, one salt and the key assignment. All twelve controls were
rejected. Expected rejection messages appear after `CONTROL` markers
in those logs. Separately, the C helper agreed with Falcon's public
verification API on 100 compressed/padded signatures across ten keys;
100 modified messages and 100 modified salts were rejected.

For comparison, the previous README table used a shared synthetic
target and timed only the proof check:

| Demo | Signers | Prove | Check proof |
|---|---:|---:|---:|
| `agg_sig.py` | 500 | 2.42 s | 1.01 s |
| `agg_sig.py` | 1,000 | 6.96 s | 2.54 s |
| `agg_sig_dec_all.py` | 500 | 1.46 s | 0.69 s |
| `agg_sig_dec_all.py` | 1,000 | 2.72 s | 1.16 s |

The original baseline timings were single runs from the September 30
bundle; the decomposed baselines were ten-trial medians from Runs 10
and 12. Run 13 measures the extra work directly within each trial.
The decomposed statement's relaxed norm constraint is unchanged, so
these successful tests do not establish equivalence to standard
Falcon verification.

Raw logs and source snapshots,
metadata,
summary and
hash validation
preserve the evidence. The [build guide](BUILD.md#salted-public-input-benchmark)
gives the commands. The completed remote run remains in
`~/pq-public-inputs-20261002`.

### Run 14: paired individual and common salts, 2026-10-27

The original `agg_sig.py` relation was tested at 500 and 1,000 signers
with individual salts and one shared 40-byte salt. The same r7i.8xlarge
and CPU 2 were used, with LaZer `e382e584`, LaBRADOR `18b6814b` and
`FIX_LING_SPLIT`. Native proof libraries were reused unchanged. The
instance now runs Python 3.14.4, so only the Python CFFI binding was
rebuilt in an isolated directory; its old Python 3.12 extension could
not be imported by the current interpreter.

Each of ten trials at each signer count generated a fresh synthetic key
set and 32-byte message, reused by both salt modes. Fixture hashes and
public-input hashes matched within all 20 pairs. Modes ran sequentially
in fresh processes, with the first case rotated between trials. Fixture
generation and key loading are excluded from proving time. The common
target remains fixed across sampling retries, and the verifier hashes
the shared salt and message once. Norm constraints are unchanged.

Medians of ten trials per case:

| Signers | Salt mode | Estimated proof + salt payload | Prove | Hash | Build statement | Check proof | Total verify |
|---|---|---:|---:|---:|---:|---:|---:|
| 500 | Individual | 132.46 KiB | 2.297 s | 6.458 ms | 220.3 ms | 1.000 s | 1.227 s |
| 500 | Common | 112.97 KiB | 2.304 s | 0.079 ms | 216.5 ms | 0.992 s | 1.208 s |
| 1,000 | Individual | 152.06 KiB | 6.511 s | 12.759 ms | 440.9 ms | 2.451 s | 2.904 s |
| 1,000 | Common | 113.04 KiB | 6.513 s | 0.093 ms | 435.3 ms | 2.464 s | 2.900 s |

The proof estimates stayed at 112.93 KiB for 500 signers and 113.00 KiB
for 1,000 in every trial. The payload column adds 40 bytes per signer in
individual mode or 40 bytes total in common mode; framing is excluded.
Common-salt proving medians were 0.3% and 0.02% higher, while total
verification medians were 1.5% and 0.1% lower, respectively. Trial ranges
overlapped for both metrics at both sizes. The comparison with Run 13
also includes the Python runtime change and different host conditions;
the paired rows above isolate salt mode more closely.

Maximum whole-process RSS was 936.4 MiB and 948.7 MiB for the two
500-signer modes, and 2,542.6 MiB and 2,542.5 MiB at 1,000. These peaks
include fixture preparation and the first trial's rejection controls.

All 40 proofs passed verification against independently rebuilt public
statements. The first trial of each case rejected a changed message,
salt and key assignment, and both common-salt cases rejected mixed salts:
14 negative controls in total. Four additional eight-signer smoke tests
passed, covering both salt modes and the original individual-salt path
for both demos. The hash helper again passed 100 signature checks and
rejected all 100 changed messages and 100 changed salts.

Tracked source state and native-library hashes were unchanged after the
run. All 90 downloaded artifacts were checked against remote SHA-256
hashes. Raw logs, 20 synthetic key fixtures, binding-build records and
summaries are retained locally in `aws-logs/common-salt-20261027`; the
remote directory is `~/arc/lazer-common-salt-20261027`.

This is a performance test of fixed-target sampling and aggregation.
It does not implement production deterministic signing or establish
security of the modified signer. The
[build guide](BUILD.md#common-salt-comparison) reproduces the comparison.
