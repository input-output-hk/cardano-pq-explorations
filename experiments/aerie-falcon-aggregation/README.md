# Aerie Falcon aggregation benchmarks

Measure aggregate size, proving and verification time, and peak memory
for [Aerie](https://github.com/a16z/aerie) aggregation of Falcon-512 and
Falcon-1024 signatures at batch sizes of 500 and 1,000. Aerie uses
[Akita](https://github.com/LayerZero-Labs/akita), a lattice-based
polynomial commitment scheme, to prove Falcon signature validity.

## Results

Our measurements use an [AWS r7i.8xlarge](https://aws.amazon.com/ec2/instance-types/r7i/)
with 32 vCPUs (16 physical cores), 256 GiB RAM and an Intel Xeon Platinum
8488C processor. Our AWS measurements use native builds with AVX-512
enabled, although Aerie does not require it. Unless stated otherwise, proving uses
16 threads and verification uses one thread. Times are medians of seven
trials after warmup; memory is the largest process peak across those
trials. See [method](#method) for the measurement scope.

### Aggregation performance

Aggregate sizes include individual 40-byte salts.
The authors' [published results](https://github.com/a16z/aerie/blob/49b6c212c209286c536196f53618823ffdf0e899/README.md#results)
use an Apple M4 Max with 12 performance cores, 4 efficiency cores and
64 GiB RAM.

| Machine | Scheme | No. of Sigs | Prove | Verify | Aggregate size | Peak memory |
|---|---|---:|---:|---:|---:|---:|
| Apple M4 Max (authors) | Falcon-512 | 1,024 | 132 ms | 5.5 ms | 102 KiB | 198 MiB |
| Apple M4 Max (authors) | Falcon-1024 | 1,024 | 169 ms | 7.2 ms | 103 KiB | 286 MiB |
| AWS r7i.8xlarge | Falcon-512 | 500 | 253.1 ms | 8.2 ms | 81.21 KiB | 180.1 MiB |
| AWS r7i.8xlarge | Falcon-512 | 1,000 | 279.7 ms | 9.4 ms | 100.88 KiB | 221.4 MiB |
| AWS r7i.8xlarge | Falcon-1024 | 500 | 269.4 ms | 9.3 ms | 81.42 KiB | 221.8 MiB |
| AWS r7i.8xlarge | Falcon-1024 | 1,000 | 345.1 ms | 12.2 ms | 101.88 KiB | 307.4 MiB |

### Common salt

Sharing one salt reduces aggregate size but gives no verification speedup.
The common-salt results below and the individual-salt AWS rows above come
from the same run, using the same executable, public keys and messages.

| Scheme | No. of Sigs | Common-salt aggregate | Verify, common salt |
|---|---:|---:|---:|
| Falcon-512 | 500 | 61.72 KiB | 8.2 ms |
| Falcon-512 | 1,000 | 61.88 KiB | 9.4 ms |
| Falcon-1024 | 500 | 61.95 KiB | 9.3 ms |
| Falcon-1024 | 1,000 | 62.85 KiB | 12.2 ms |

Common-salt mode still computes a separate hash target for each signer
because the hash input includes the public key. This variant requires the additional signer assumption
described under [security scope](#security-scope).

For `N` signatures, replacing the individual 40-byte salts with one
shared salt gives an estimated saving of `40 × (N - 1)` bytes.

### Thread scaling

The thread sweep measures 1, 2, 4, 8, 16 and 32 proving threads with
the same executable and individual-salt fixtures as the main table.
Each configuration has seven trials. Paired salt comparisons at 16 threads
ran before and after the sweep in the same session; the AWS rows in the
main table report the final comparison. The sweep's 16-thread medians are
within 1.8% of those rows, with overlapping trial ranges.

| Scheme | No. of Sigs | 1 thread | 2 threads | 4 threads | 8 threads | 16 threads | 32 threads |
|---|---:|---:|---:|---:|---:|---:|---:|
| Falcon-512 | 500 | 481.9 ms | 334.4 ms | 270.1 ms | 253.7 ms | 249.9 ms | 250.6 ms |
| Falcon-512 | 1,000 | 641.1 ms | 417.9 ms | 320.2 ms | 289.2 ms | 278.9 ms | 277.8 ms |
| Falcon-1024 | 500 | 635.6 ms | 416.7 ms | 314.9 ms | 287.1 ms | 274.1 ms | 275.8 ms |
| Falcon-1024 | 1,000 | 978.7 ms | 619.5 ms | 444.2 ms | 374.7 ms | 339.5 ms | 347.4 ms |

Sixteen threads give a 1.93-2.30× speedup over one thread for Falcon-512
and 2.32-2.88× for Falcon-1024. Eight threads take 1.5-3.7% longer than
sixteen for Falcon-512, and 4.7-10.4% longer for Falcon-1024. Moving from
16 to 32 changes the medians by at most 2.3%, within overlapping trial
ranges.

The Akita opening proof accounts for roughly 73-83% of proving time at
sixteen threads and gains little beyond four to eight threads. These
measurements do not separate serial work from scheduling or memory costs
within Akita.

## Method

We used Aerie `49b6c212` with Akita `e023b6a4`, built with Rust 1.95 and
locked dependencies. Each configuration reuses one generated batch of
distinct keys and messages across trials, with a discarded warmup before
each measurement. These repetitions measure timing variation on fixed
inputs. Up to sixteen proving threads use one thread per physical core;
thirty-two uses both hardware threads.

- **Proving time** includes input verification, proof generation and
  aggregate encoding. Signature generation and reusable setup are excluded.
- **Verification time** includes decoding, public-input hashing and the
  proof check, with reusable setup excluded. Public-key encoding is checked
  while loading inputs. Verification follows proving in the same process,
  so these are warm measurements.
- **Aggregate size** includes salts and headers. Public keys and messages
  are supplied separately; Leios framing and signer identification are
  additional.
- **Peak memory** is the largest whole-process resident memory usage,
  including setup, proving and verification, measured with
  `/usr/bin/time -v`.

Inputs use `fn-dsa` 0.3.0's
[supported signing mode](https://github.com/a16z/aerie/blob/49b6c212c209286c536196f53618823ffdf0e899/specs/falcon.md#22-falcon-verification-relation):
Falcon v1.2's padded encoding with message framing that includes a
public-key hash. Falcon v1.2's salt-and-message-only hash format is
unsupported; compatibility with arbitrary Falcon signers or final
FIPS 206 is not claimed.

All measured proofs passed both verifier modes, and the rejection
controls passed. The batches use distinct messages, whereas Leios voters
sign one shared announcement. Complete Leios certificate validation and
performance on older CPUs remain unmeasured.

## Security scope

The [paper bundled with the tested release](https://github.com/a16z/aerie/blob/49b6c212c209286c536196f53618823ffdf0e899/paper/aerie.pdf)
gives a classical random-oracle analysis. The common-salt variant requires
an additional fixed-target signer assumption. These benchmarks do not
establish that assumption, validate production deterministic signing, or
establish security in the quantum random-oracle model.

The [implementation checklist](https://github.com/a16z/aerie/blob/49b6c212c209286c536196f53618823ffdf0e899/specs/falcon.md#122-open-obligations)
lists further validation and review before production use. Successful
benchmarks are not a security audit.

## Reproduce

The scripts require Linux, Rust 1.95, Python 3, Git, GNU `time` and
`taskset`. CPU affinities are configured for the benchmark host's
16 physical cores and 32 hardware threads; adjust them for other CPU
topologies. From this repository's root, choose a fresh working directory:

```bash
source "$HOME/.cargo/env"
experiment_dir="$PWD/experiments/aerie-falcon-aggregation"
aerie_work="$HOME/aerie-benchmark"
aerie_checkout="$aerie_work/aerie"
aerie_results="$aerie_work/results"

git clone https://github.com/a16z/aerie.git "$aerie_checkout"
git -C "$aerie_checkout" checkout 49b6c212c209286c536196f53618823ffdf0e899
mkdir -p "$aerie_results"
(
  cd "$aerie_checkout"
  RUSTFLAGS="-C target-cpu=native" cargo bench --locked -p aerie-bench \
    --features falcon-bench --bench falcon --no-run --message-format=json \
    > "$aerie_results/build.jsonl" 2> "$aerie_results/build.log"
)
python3 "$experiment_dir/run.py" "$aerie_checkout" "$aerie_results" --backend native \
  > "$aerie_results/runner.log" 2>&1
python3 "$experiment_dir/summarize.py" "$aerie_results" \
  > "$aerie_results/summary.md"
```

The [runner](run.py) generates inputs and runs the measurements and
rejection controls; the [summary script](summarize.py) writes `summary.json`.

The thread sweep and salt comparisons reuse that executable and its inputs.
The salt comparisons before and after the sweep check for timing drift;
the tables above use the final comparison:

```bash
python3 "$experiment_dir/run-common-salt.py" "$aerie_checkout" \
  "$aerie_results" "$aerie_work/common-salt-before" --backend native
python3 "$experiment_dir/run-thread-scaling.py" "$aerie_checkout" \
  "$aerie_results" "$aerie_work/threads" --backend native
python3 "$experiment_dir/summarize.py" "$aerie_work/threads" \
  > "$aerie_work/threads/summary.md"
python3 "$experiment_dir/run-common-salt.py" "$aerie_checkout" \
  "$aerie_results" "$aerie_work/common-salt" --backend native
```

Use fresh output directories for reruns. The scripts retain trial output
and provenance alongside the summaries.
