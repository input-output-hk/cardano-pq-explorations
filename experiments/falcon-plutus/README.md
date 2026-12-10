# Falcon-512 signature verification in Plutus — PoC + cost measurement

**Goal.** Test whether FN-DSA/Falcon-512 — the most compact PQ signature
(PQ-TRANSACTIONS.md §2.2: 897-B pk, 666-B sig) and the scheme the report
assumed would need _new verification builtins_ (§5) — can be verified
on-chain **today**, with existing Plutus V3 builtins only, and measure
what it costs against mainnet execution budgets.

**Answer: yes, barely.** A structure-faithful Falcon-512 verifier that
consumes the reference implementation's exact wire formats fits a
mainnet transaction at **~95% of the memory limit and ~88% of the cpu
limit** — with a 1,563-B witness (smallest of any scheme measured in
this workstream), a stateless key, and unlimited signatures per key.
The two verdicts jointly: feasible as a single-purpose spend, but with
no budget left for anything else in the transaction, and hostage to the
cost model; a SHAKE-256 XOF builtin (for fidelity) or a native FN-DSA
verify builtin (for cost) remains the right long-term answer.

|                 |                                                                                                  |
| --------------- | ------------------------------------------------------------------------------------------------ |
| verifier        | [lib/falcon.ak](lib/falcon.ak) (+ generated decode table [lib/falcon_tab.ak](lib/falcon_tab.ak)) |
| vault validator | [validators/falcon_vault.ak](validators/falcon_vault.ak) (11,822 B compiled)                     |
| witness         | 1,563 B (897-B pk + 666-B sig)                                                                   |
| uses/key        | unlimited, **stateless**                                                                         |

## What is (and isn't) faithful

Everything follows the Falcon reference implementation **except the
XOF**: Plutus V3 has no SHAKE-256, so HashToPoint expands
`blake2b_256(salt || msg)` in counter mode instead of `SHAKE256(salt ||
msg)` — the same hash-swap precedent as `xmss_rfc_blake` in
[hash-sigs-plutus](../hash-sigs-plutus/). Consequences: byte-conformance
with FIPS 206 / the reference KATs is **impossible on-chain today** (this
is a finding, not an implementation gap), and signers must run the same
blake2b-XOF hash-to-point. Everything else is the reference's:

- pk: `0x09 || modq_encode(h)`, 897 B, 14-bit-packed, coefficients < q
  rejected otherwise;
- sig: `0x39 || salt(40 B) || comp_encode(s2)` zero-padded to 666 B
  (`FALCON_SIG_PADDED_SIZE(9)`), with the reference decoder's reject
  conditions enforced: non-zero padding, "minus zero", unary runs > 15
  (|coeff| > 2047);
- hash-to-point rejection sampling: accept 16-bit `t < 5q` as `t mod q`;
- accept iff `||(c - s2*h mod q, s2)||^2 <= 34,034,726` (⌊β²⌋).

**Test vectors are synthetic** (verification-path-complete, not KATs):
`gen_vectors.py` samples short `(s1, s2)` at the Falcon σ = 165.74,
computes `c = HashToPoint(salt || msg)`, and solves `h = (c - s1)/s2` in
the NTT domain, so `(pk, sig, msg)` satisfies exactly what a verifier
checks; the pk simply has no NTRU trapdoor, which no verifier can
detect. Every vector is checked in Python against an exact mirror of the
on-chain algorithm (including the Kronecker slot layout) _and_ an
independent NTT negacyclic product before being emitted.

## The trick that makes it fit: Kronecker substitution

The verification equation needs one ring product `s2*h mod (x^512+1, q)`.
Schoolbook is ~262k on-chain multiplies (>10× the cpu budget in
interpreter overhead alone); an NTT is ~14k butterflies (still ~50k+
builtin calls). Instead, both polynomials are packed into single big
integers at 40-bit slot spacing — slot values < 2^14, so convolution
coefficients (< 512·q² < 2^37) never carry across slots — and multiplied
with **one `multiply_integer` call** (GMP does the O(n log n) work
natively, and the cost model charges almost nothing for it). The 1023
convolution coefficients are sliced back out of the 5,120-B product
bytestring and folded negacyclically: `(s2*h)_i = c_i - c_{i+512} mod q`.

## How to run

```
python3 gen_vectors.py   # lib/vectors_falcon.ak (not checked in; < 1 s)
aiken check              # 11 tests; prints mem/cpu execution units
aiken build              # compiles the vault validator (plutus.json)
```

Toolchain: aiken v1.1.21, stdlib v2.2.0 (validator wrapper only).

## Results (aiken v1.1.21, Plutus V3 cost model)

"% tx" = share of mainnet `maxTxExecutionUnits`: memory 17,500,000,
cpu 10,000,000,000. Witness 1,563 B, script 11,822 B throughout.

| verification                                | mem         | % tx      | cpu            | % tx      |
| ------------------------------------------- | ----------- | --------- | -------------- | --------- |
| valid, 32-B (tx-id-shaped) msg              | 16,515,386  | **94.4%** | 8,781,125,487  | **87.8%** |
| valid, 102-B msg                            | 16,412,776  | 93.8%     | 8,735,863,151  | 87.4%     |
| valid, \|coeff\| ≥ 1024 (decoder slow path) | 16,569,242  | 94.7%     | 8,808,033,666  | 88.1%     |
| reject: norm > β² (worst measured)          | 16,589,257  | **94.8%** | 8,812,507,154  | **88.1%** |
| reject: tampered s2 / wrong msg / wrong pk  | ~16,530,000 | 94.5%     | ~8,790,000,000 | 87.9%     |
| reject: minus-zero encoding                 | 5,373,971   | 30.7%     | 2,572,441,020  | 25.7%     |
| reject: non-zero padding                    | 10,091,134  | 57.7%     | 4,966,810,060  | 49.7%     |
| reject: unary run > 15                      | 1,762,534   | 10.1%     | 740,624,993    | 7.4%      |
| reject: bad header byte                     | 9,709       | 0.006%    | 2,220,541      | 0.02%     |

Unlike the hash-based schemes there is **no adversarial cost cliff**:
every loop is fixed-shape (512 coefficients, ~546 XOF chunks, one
multiply), so cost varies ~1% across all full verifications; the only
input-dependent work — hash-to-point rejections and unary run lengths —
is bounded by the rejection rule and the fixed 625-B signature body.

## What was learned (measurement notes)

1. **Feasibility verdict**: Falcon-512 with real wire formats verifies
   within mainnet limits — worst measured 94.8% mem / 88.1% cpu — as
   essentially the _only_ thing the transaction does. Against the
   hash-based results (WOTS+ worst 40%/46%, XMSS ~45%/52%): ~2× the
   cost, in exchange for a 1,563-B reusable stateless key vs 2.1–2.5 kB
   single-use / stateful-1024-use witnesses. The lib-level margin
   (~0.9M mem) must also absorb the validator's script-context
   overhead, so treat this as "fits, with nothing to spare".
2. **Cost is CEK-machine-bound, and the cost model knows nothing about
   polynomials**: every machine step costs 100 mem / 16k cpu, so the
   budget is spent on ~165k interpreter steps for the per-coefficient
   loops, not on cryptography. The one number-theoretic heavy operation
   — the ring product via one Kronecker `multiply_integer` — is nearly
   free. A native FN-DSA verify builtin would collapse the whole thing
   by ~100×.
3. **The optimization arc (3.8× mem, 2.6× cpu)**: the naive
   bit-recursive decoders measured 62.0M mem / 22.5G cpu — 3.5×/2.3×
   _over_ budget. Getting under: arithmetic field extraction from
   byte-aligned 24-bit windows via power-of-two table slices (62→25M),
   a 2,048-entry lookup table resolving a compressed coefficient in one
   slice for unary runs ≤ 2, two coefficients per decode frame, 8-way
   pk decode, the hash/norm loop unrolled 8 chunks per frame, 40-bit
   Kronecker slots (25→16.5M). Staged reject tests double as a profiler:
   header/pk/comp/padding rejects bracket each stage's cost.
4. **Script size is the second wall**: the cost-optimal configuration
   (4-B table entries, 16-chunk full unroll: 15.59M mem / 8.53G cpu)
   compiles to 21,025 B — over the 16,384-B `maxTxSize`, hence
   **undeployable**; no transaction can carry it even as a reference
   script. The shipped configuration trades +1.0M mem for −9.2 kB,
   landing at 11,822 B: deploy once as a reference script (~12.3 kB
   tx), spend with a 1.6 kB redeemer.
5. **The missing primitive is a XOF, not a hash**: Plutus V3's
   `keccak_256` cannot emulate SHAKE-256 (fixed 32-B output, different
   padding), so no on-chain Falcon can be FIPS-206-byte-conformant
   today. A SHAKE-256 builtin (or extendable-output Keccak) is the
   minimal CIP that would make this verifier KAT-testable; the blake2b
   counter XOF used here preserves the security structure but forks the
   signer.

Interpretation — scheme choice, deployment models, key-management
policy — lives in [../../reports/PQ-TRANSACTIONS.md](../../reports/PQ-TRANSACTIONS.md)
(§2.2, §3, §5) and is not duplicated here. Falcon _signing_ remains
dangerous to implement (FP Gaussian sampling; _Do Not Disturb a
Sleeping Falcon_, Lin et al., EUROCRYPT 2025,
[ePrint 2024/1709](https://eprint.iacr.org/2024/1709)); nothing here
touches signing.
