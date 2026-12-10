# PORS+FP wire format (pq-sphincs)

No reference implementation of PORS+FP (Abri-Katz, eprint 2025/2069)
exists; the paper specifies algorithms over random oracles and leaves
every byte-level encoding open. This file pins the choices this crate
made. Any independent implementation matching this document verifies our
signatures and vice versa.

The scheme instantiated here is the paper's SPHINCS+ integration with a
WOTS+C hypertree (Table 6 / the Kudinov-Nick headline combination). Keys
are byte-identical to SPHINCS+C's (`sk = SK.seed || SK.prf || PK.seed ||
PK.root`, `pk = PK.seed || PK.root`); the hypertree is untouched, so
everything below concerns the FTS layer and the message binding.

## Parameters

`(n, full_height, d, w, wots_zero_bits)` as in SPHINCS+C, plus `t` (total
PORS leaves, any value >= 2), `k` (subset size), `m_max` (auth budget).
Derived: `h = ceil(log2 t)`, `s = t - 2^(h-1)`.

## Signature layout

```
R                [n]        PRF_msg(SK.prf, optrand, m), as SPHINCS+
fp_counter       [4, BE]    forced-pruning counter, counting from 0
secrets          [k*n]      x_i for i in the subset, ascending leaf index
auth             [m_max*n]  Octopus values in traversal order (below),
                            zero-padded; verifier rejects nonzero padding
d layers of:
  WOTS+C sig     [len1*n]
  auth path      [(full_height/d)*n]
  wots_counter   [4, BE]    counting from 1; 0 is rejected
```

Total: `n + 4 + (k + m_max)*n + d*(len1*n + (full_height/d)*n + 4)`.

## H2: message binding and subset derivation

Per counter trial, a byte stream is derived and consumed left to right:

- SHAKE modes: `stream = SHAKE256(R || pk || m || fp_counter_be4)`.
- Sha2Simple: `stream = MGF1-SHA-256(R || PK.seed || SHA-256(R || pk ||
m || fp_counter_be4))`, mirroring the SLH-DSA H_msg construction.

From the stream, in order:

1. `tree`: `ceil(tree_bits/8)` bytes, big-endian, masked to
   `tree_bits = (full_height/d)*(d-1)` bits (0 bytes read when d = 1).
2. `leaf_idx`: `ceil(leaf_bits/8)` bytes, masked to `full_height/d` bits.
3. Subset: repeat { read `ceil(b/8)` bytes where `b = ceil(log2 t)`,
   take the value big-endian masked to the low `b` bits, reject if
   `>= t` or already drawn } until k distinct indices. The subset is
   then used in ascending order everywhere.

Both the hypertree position and the subset are re-derived on every
counter trial (the paper's joint `j | I := H2(M' || ctr)`).

The signer accepts the first counter (starting from 0) whose Octopus
authentication set has at most `m_max` nodes; the verifier re-derives
everything from the transmitted counter and rejects if the set exceeds
`m_max`. We cap the search at 2^30 trials.

## Tree shape and hashing

Left-filled tree: leaves `0..2s` sit at the deepest level ("deep",
children of level-(h-1) positions `0..s`); leaves `2s..t` sit directly at
level h-1, position `i - s` ("shallow").

Hashing reuses the SPHINCS+ tweakable-hash addressing in place of the
paper's explicit position strings (same role: position binding plus
per-instance domain separation). The FTS address starts from the layer-0
WOTS address (layer 0, hypertree tree index, keypair = leaf_idx), then:

- leaf secret: type FORSPRF (6), tree_height 0, tree_index = global leaf
  index i; `x_i = PRF(PK.seed, SK.seed, addr)`.
- leaf value: type FORSTREE (3), tree_height 0, tree_index i;
  `y_i = Th(x_i)`. All t leaves use height 0, whichever depth they live
  at; global indices keep them distinct.
- internal node, level v >= 1, position p: type FORSTREE, tree_height v,
  tree_index p; value `Th(left || right)`.

The tree root is used directly as the message signed by the layer-0
WOTS+C instance (no FORSPK-style final compression).

## Octopus traversal and auth ordering

Deterministic bottom-up merge; the emission order of missing siblings is
the wire order of the auth values:

1. Deep chosen leaves, ascending: consecutive siblings pair up; a lone
   node emits its sibling `(level 0, pos^1)`. Parents (level-1 positions,
   all `< s`) are collected ascending.
2. Level-1 working set = those parents followed by the shallow chosen
   leaves at positions `i - s` (all `>= s`, so the set stays sorted).
3. For v = 1 .. h-1: pair up ascending as above, emitting missing
   siblings `(v, pos^1)`, producing the level-(v+1) set.

The verifier runs the same traversal, consuming auth values in order
where the signer emitted them, and additionally rejects when (a) the
traversal needs more than `m_max` values or (b) any padding byte after
the consumed values is nonzero. Rule (b) is stricter than the paper
(which only pads for fixed length) and removes signature malleability in
the padding region.

## Deviations from the paper, summarised

- Position strings replaced by ADRS tweaks (same separation guarantees,
  native to the SPHINCS+ hash framework).
- Root used directly as the OTS message (no extra compression hash).
- Zero padding is enforced, not just produced.
- fp_counter starts at 0 per the paper's algorithm; note this differs
  from the SPHINCS+C fork's counters, which start at 1.
- Search budget fixed at 2^30 trials (paper: unbounded loop).
