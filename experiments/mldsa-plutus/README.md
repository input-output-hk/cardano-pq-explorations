# ML-DSA-44 signature verification in Plutus — PoC + cost measurement

**Goal.** Same question as [falcon-plutus](../falcon-plutus/), for the
scheme NIST recommends as the default (FIPS 204, ML-DSA-44 / Dilithium2):
can it be verified on-chain with existing Plutus V3 builtins, and what
does it cost against mainnet execution budgets?

**Answer: no — by ~2.5×.** A structure-faithful ML-DSA-44 verifier
measures **~251% of the memory limit and ~244% of the cpu limit**;
expanding the matrix A from ρ alone exceeds the entire cpu budget. Even
the best case — A precomputed off-chain as trusted key material — lands
at **~158% mem / ~138% cpu**. Where Falcon-512 squeaked in at ~95%/88%,
ML-DSA-44 is out of reach of today's budgets, and the gap is too large
for optimization to close (this code already applies the falcon-plutus
playbook; the known remaining headroom is ~15–25%). On-chain ML-DSA
needs a native verify builtin or a several-fold budget raise — this
experiment turns that claim from an assumption into a measurement.

|                 |                                                                                                                                                     |
| --------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| verifier        | [lib/mldsa.ak](lib/mldsa.ak) (`verify` + `verify_precomp`)                                                                                          |
| vault validator | [validators/mldsa_vault.ak](validators/mldsa_vault.ak) (3,182 B — code-small, execution-huge: the mirror image of Falcon's 11.8 kB / 95% trade-off) |
| witness         | 3,732 B (1,312-B pk + 2,420-B sig); +32,768 B A for `verify_precomp`                                                                                |
| uses/key        | unlimited, **stateless**                                                                                                                            |

## What is (and isn't) faithful

**Vectors are REAL signatures**: unlike Falcon (whose signing needs
floating-point Gaussian sampling), ML-DSA signing is plain integer
arithmetic, so `gen_vectors.py` implements full keygen
(t = A·s1 + s2, Power2Round) and the FIPS 204 rejection-sampling signing
loop (z / r0 / ct0 bounds, MakeHint, ω cap — vectors took 4 and 8
attempts). No synthetic-key shortcut anywhere.

Deviations, all forced by Plutus V3 having no SHAKE builtin and mirrored
exactly on both sides: every SHAKE-128/256 becomes a blake2b-256 counter
XOF (ExpandA chunks: 3 B big-endian masked to 23 bits, 10 per 32-B
block); tr and μ are 32 B (spec: 64 B); ExpandA's output is used directly
as the ring-domain matrix A (the spec's Â is NTT-domain; with the XOF
already swapped both are equally pseudorandom, and no NTT exists anywhere
in this verifier). So, as with Falcon: FIPS 204 byte-conformance is
**impossible on-chain today**, and that is a finding about missing
builtins, not about this code.

Everything else is FIPS 204's, bit-exact: pk = ρ ∥ SimpleBitPack(t1, 10)
(1,312 B); sig = c̃(32) ∥ BitPack(z, 18 bits)(2,304) ∥ HintBitPack(84) =
2,420 B; the ‖z‖∞ ≥ γ1−β reject, hint canonicality (counts monotone ≤ ω,
positions strictly increasing, zero padding), SampleInBall's swap chain,
Decompose/UseHint including the q−1 wrap, and the accept condition
c̃ = H(μ ∥ w1Encode(UseHint(h, A·z − c·t1·2^d))). Conveniently, ML-DSA-44's
c̃ is exactly 32 B — a native `blake2b_256` output.

The ring arithmetic scales the falcon-plutus Kronecker trick up one size:
polynomials pack into 2,048-B integers at 64-bit slots (q < 2^23; a
4-term A·z dot product plus the c·t1 term keeps every convolution slot
< 5·256·q² < 2^57), so each of the four w′ polynomials costs **five
`multiply_integer` calls** and some integer additions — the dot product
is summed as plain big integers before a single 4,096-B extraction. The
20 ring products that would be ~5M schoolbook multiplies are a rounding
error in the budget; the cost is everything else.

## How to run

```
python3 gen_vectors.py   # real keygen+sign; lib/vectors_mldsa.ak (~1 s)
aiken check              # 11 tests; prints mem/cpu execution units
aiken build              # compiles the vault validator (plutus.json)
```

Toolchain: aiken v1.1.21, stdlib v2.2.0 (validator wrapper only).

## Results (aiken v1.1.21, Plutus V3 cost model)

"% tx" = share of mainnet `maxTxExecutionUnits`: memory 17,500,000,
cpu 10,000,000,000.

| verification                               | mem         | % tx     | cpu             | % tx     |
| ------------------------------------------ | ----------- | -------- | --------------- | -------- |
| **full** (ExpandA on-chain), 32-B msg      | 44,016,446  | **251%** | 24,356,585,995  | **244%** |
| full, 102-B msg                            | 43,923,872  | 251%     | 24,308,750,431  | 243%     |
| **A precomputed** (32,768-B trusted input) | 27,727,768  | **158%** | 13,786,231,720  | **138%** |
| — implied ExpandA alone                    | ~16,290,000 | 93%      | ~10,570,000,000 | **106%** |
| reject: tampered z / wrong msg / wrong pk  | ~27,729,000 | 158%     | ~13,787,000,000 | 138%     |
| reject: hint count / order / padding       | ~6,600,000  | 38%      | ~2,640,000,000  | 26%      |
| reject: z out of range                     | 23,390      | 0.13%    | 6,776,591       | 0.07%    |
| reject: truncated pk/sig                   | 19,451      | 0.11%    | 4,113,151       | 0.04%    |

Cost is input-independent to within ~0.5%: all loops are fixed-shape;
the only variance is XOF rejection counts and the hint count (≤ ω).

## What was learned (measurement notes)

1. **Feasibility verdict**: ML-DSA-44 does not fit — 2.5× over both
   mainnet limits, and still 1.6×/1.4× over with the matrix A expansion
   (the single biggest block: ~16.3M mem, ~10.6G cpu — more cpu than the
   whole budget) hoisted off-chain entirely. The measured on-chain
   ordering — Falcon-512 ~0.95× budget, ML-DSA-44 ~2.5× — inverts the
   usual "ML-DSA is the safe default, Falcon is the difficult one"
   guidance: on Plutus, Falcon's q = 12,289 / n = 512 / single ring
   product is what the CEK cost structure rewards, while ML-DSA's
   4,096-coefficient matrix expansion and 20 ring products are what it
   punishes. (Falcon's difficulty is signer-side FP sampling, which
   never touches the chain.)
2. **Why the gap resists optimization**: on-chain cost is CEK machine
   steps (100 mem / 16k cpu each) times coefficients touched. ML-DSA-44
   touches ~7,200 coefficient-loop iterations (ExpandA 4,096, z 1,024,
   t1 1,024, w′ extraction 1,024) vs Falcon-512's ~1,500 — and this
   implementation already uses the falcon-plutus playbook (10-chunk
   block fast paths, 4-coefficient batched slot packing, one-shot
   2^d scaling). Inlining the remaining helpers and pair-unrolling
   might save another 15–25%; nothing available closes 2.5× — or even
   the precomputed variant's 1.38× cpu overage.
3. **The Kronecker trick generalizes**: A·z dot products become integer
   _additions_ of products (slots sized so nothing carries), so the
   entire lattice arithmetic — 20 ring products — costs five
   `multiply_integer` calls per output polynomial. The expensive part of
   "lattice crypto on-chain" is not the lattice algebra; it is feeding
   bytes through the interpreter coefficient by coefficient.
4. **What would change the verdict**: a native ML-DSA verify builtin
   (CIP-0133-style, as the report's §5 assumes) collapses all of this
   to one call; a SHAKE builtin fixes conformance but not cost (the
   XOF's blake2b calls are ~5% of the total); a budget raise would need
   to be ~2.5× on both axes — far beyond the ~25% memory raise mainnet
   saw in 2025/26.
5. **Real-signature vectors matter**: keygen + the full rejection-
   sampling signing loop in ~200 lines of Python caught what synthetic
   vectors cannot — hint construction, the Decompose q−1 wrap, and the
   exact BitPack layouts were all validated against independently
   computed schoolbook products before a line of Aiken ran (all 11
   on-chain tests passed on first compile).

Interpretation — scheme choice, hybrid designs, CIP strategy — lives in
[../../reports/PQ-TRANSACTIONS.md](../../reports/PQ-TRANSACTIONS.md) (§2.2,
§3, §5) and is not duplicated here.
