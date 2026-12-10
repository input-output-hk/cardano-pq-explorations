#!/usr/bin/env python3
"""Generate ML-DSA-44 test vectors as an Aiken module: lib/vectors_mldsa.ak.

Unlike the Falcon PoC (whose signing needs FP Gaussian sampling), ML-DSA
signing is plain integer arithmetic, so vectors here are REAL signatures:
full keygen (t = A*s1 + s2, Power2Round) and the FIPS 204 rejection-
sampling signing loop (z/r0/ct0 bounds, MakeHint, omega cap).

Deviations from FIPS 204, all forced by Plutus V3 having no SHAKE and
mirrored exactly on-chain (lib/mldsa.ak):
  - every SHAKE-128/256 use becomes a blake2b-256 counter XOF:
    block_i = blake2b(seed || i_be4); ExpandA chunks are 3 bytes big-
    endian masked to 23 bits, 10 chunks per 32-B block (bytes 30-31
    unused); tr and mu are 32 B (spec: 64 B);
  - ExpandA output is used directly as the ring-domain matrix A (the
    spec calls it A_hat and works in the NTT domain; with the XOF
    already swapped, both are equally pseudorandom and no NTT exists
    anywhere in this verifier — the ring products are computed by
    Kronecker substitution);
  - private randomness (s1, s2, y) comes from a seeded RNG, not
    ExpandS/ExpandMask — it never touches the verifier.

Wire formats are FIPS 204's, bit-exact: pk = rho || SimpleBitPack(t1, 10)
(1,312 B); sig = c_tilde(32) || BitPack(z, 18 bits as gamma1 - z)(2,304)
|| HintBitPack(h)(84) = 2,420 B, with the spec decoders' reject rules
(z range, hint canonicality) enforced.

Self-check: every vector runs through verify(), an exact mirror of the
on-chain verifier — including the 64-bit-slot Kronecker product layout —
cross-checked against independent schoolbook negacyclic products.
"""
import hashlib
import random
from pathlib import Path

Q, N, K, L = 8380417, 256, 4, 4
ETA, TAU, OMEGA, D = 2, 39, 80, 13
GAMMA1 = 1 << 17
GAMMA2 = (Q - 1) // 88  # 95232
BETA = TAU * ETA  # 78
M44 = (Q - 1) // (2 * GAMMA2)  # 44

LIB = Path(__file__).parent / "lib"
H = lambda b: hashlib.blake2b(b, digest_size=32).digest()
rng = random.Random("mldsa-poc")

# ------------------------------ XOF --------------------------------------

def xof_bytes(seed, n):
    out = b""
    ctr = 0
    while len(out) < n:
        out += H(seed + ctr.to_bytes(4, "big"))
        ctr += 1
    return out[:n]

# --------------------------- ring helpers --------------------------------

def pmul(a, b):  # negacyclic schoolbook mod q (independent check + keygen)
    res = [0] * (2 * N)
    for i, ai in enumerate(a):
        if ai == 0:
            continue
        for j, bj in enumerate(b):
            res[i + j] += ai * bj
    return [(res[i] - res[i + N]) % Q for i in range(N)]

def padd(a, b):
    return [(x + y) % Q for x, y in zip(a, b)]

def psub(a, b):
    return [(x - y) % Q for x, y in zip(a, b)]

def matvec(A, v):  # A: KxL of polys, v: L polys -> K polys
    out = []
    for i in range(K):
        acc = [0] * N
        for j in range(L):
            acc = padd(acc, pmul(A[i][j], v[j]))
        out.append(acc)
    return out

def centered(r):  # representative in (-q/2, q/2]
    return r - Q if r > Q // 2 else r

def infnorm(p):  # for signed or mod-q coeff lists
    return max(abs(centered(c % Q)) for c in p)

# ----------------------- rounding (FIPS 204 §7.4) ------------------------

def power2round(r):
    r0 = r % (1 << D)
    if r0 > 1 << D - 1:
        r0 -= 1 << D
    return (r - r0) >> D, r0

def decompose(r):
    r0 = r % (2 * GAMMA2)
    if r0 > GAMMA2:
        r0 -= 2 * GAMMA2
    if r - r0 == Q - 1:
        return 0, r0 - 1
    return (r - r0) // (2 * GAMMA2), r0

def highbits(r):
    return decompose(r)[0]

def make_hint(z, r):
    return 1 if highbits(r) != highbits((r + z) % Q) else 0

def use_hint(h, r):
    r1, r0 = decompose(r)
    if h == 0:
        return r1
    return (r1 + 1) % M44 if r0 > 0 else (r1 - 1) % M44

# --------------------------- sampling ------------------------------------

def expand_a_poly(rho, s, r_idx):
    """RejNTTPoly with the blake2b XOF: 3-B big-endian chunks masked to
    23 bits, 10 per 32-B block, accept < q."""
    seed = rho + bytes([s, r_idx])
    out, ctr = [], 0
    while len(out) < N:
        blk = H(seed + ctr.to_bytes(4, "big"))
        ctr += 1
        for c in range(10):
            if len(out) == N:
                break
            t = int.from_bytes(blk[3 * c:3 * c + 3], "big") % (1 << 23)
            if t < Q:
                out.append(t)
    return out

def expand_a(rho):
    return [[expand_a_poly(rho, s, r) for s in range(L)] for r in range(K)]

def sample_in_ball(c_tilde):
    """FIPS 204 Alg 29 over the blake2b XOF stream: 8 sign bytes
    (LSB-first bits), then rejection-sampled swap positions."""
    stream = xof_bytes(c_tilde, 512)  # ample
    signs = int.from_bytes(stream[:8], "little")
    pos = 8
    c = [0] * N
    for i in range(N - TAU, N):
        while True:
            j = stream[pos]
            pos += 1
            if j <= i:
                break
        c[i] = c[j]
        c[j] = 1 - 2 * (signs & 1)
        signs >>= 1
    assert sum(1 for x in c if x) == TAU
    return c

# ------------------------ bit packing (LSB-first) ------------------------

def simple_bitpack(p, bits):
    acc = 0
    for i, v in enumerate(p):
        assert 0 <= v < 1 << bits
        acc |= v << bits * i
    return acc.to_bytes(bits * N // 8, "little")

def simple_bitunpack(b, bits):
    acc = int.from_bytes(b, "little")
    return [acc >> bits * i & (1 << bits) - 1 for i in range(N)]

def zpack(z):  # signed coeffs stored as gamma1 - z, 18 bits
    return simple_bitpack([GAMMA1 - c for c in z], 18)

def hint_bitpack(h):  # h: K polys of 0/1
    y = bytearray(OMEGA + K)
    idx = 0
    for i in range(K):
        for j in range(N):
            if h[i][j]:
                y[idx] = j
                idx += 1
        y[OMEGA + i] = idx
    return bytes(y)

# ------------------------------ keygen / sign ----------------------------

def keygen(tag):
    rho = H(b"mldsa-poc-rho" + tag)
    A = expand_a(rho)
    s1 = [[rng.randint(-ETA, ETA) for _ in range(N)] for _ in range(L)]
    s2 = [[rng.randint(-ETA, ETA) for _ in range(N)] for _ in range(K)]
    t = matvec(A, [[c % Q for c in p] for p in s1])
    t = [padd(ti, [c % Q for c in s2i]) for ti, s2i in zip(t, s2)]
    t1 = [[power2round(c)[0] for c in p] for p in t]
    t0 = [[power2round(c)[1] for c in p] for p in t]
    pk = rho + b"".join(simple_bitpack(p, 10) for p in t1)
    assert len(pk) == 1312
    return pk, A, s1, s2, t0, t1

def w1_encode(w1):
    return b"".join(simple_bitpack(p, 6) for p in w1)

def sign(msg, pk, A, s1, s2, t0):
    tr = H(pk)
    mu = H(tr + msg)
    attempts = 0
    while True:
        attempts += 1
        y = [[rng.randint(-GAMMA1 + 1, GAMMA1) for _ in range(N)]
             for _ in range(L)]
        w = matvec(A, [[c % Q for c in p] for p in y])
        w1 = [[highbits(c) for c in p] for p in w]
        c_tilde = H(mu + w1_encode(w1))
        c = sample_in_ball(c_tilde)
        cq = [x % Q for x in c]
        # z = y + c*s1, with c*s1 taken as centered values
        z = [[yp[i] + centered(cs1[i]) for i in range(N)]
             for yp, cs1 in zip(y, (pmul(cq, [x % Q for x in sp])
                                    for sp in s1))]
        if max(infnorm(p) for p in z) >= GAMMA1 - BETA:
            continue
        wcs2 = [psub(wp, pmul(cq, [x % Q for x in sp]))
                for wp, sp in zip(w, s2)]
        if max(infnorm([decompose(c_)[1] for c_ in p]) for p in wcs2) \
                >= GAMMA2 - BETA:
            continue
        ct0 = [pmul(cq, [x % Q for x in tp]) for tp in t0]
        if max(infnorm(p) for p in ct0) >= GAMMA2:
            continue
        h = [[make_hint((-ct0[i][j]) % Q, (wcs2[i][j] + ct0[i][j]) % Q)
              for j in range(N)] for i in range(K)]
        if sum(sum(p) for p in h) > OMEGA:
            continue
        # property the verifier relies on
        wprime = [padd(wcs2[i], ct0[i]) for i in range(K)]
        assert [[use_hint(h[i][j], wprime[i][j]) for j in range(N)]
                for i in range(K)] == w1
        sig = c_tilde + b"".join(zpack(p) for p in z) + hint_bitpack(h)
        assert len(sig) == 2420
        return sig, attempts

# ------------- verifier: exact mirror of lib/mldsa.ak --------------------

KQBIG = Q << 35  # multiple of q, larger than any 57-bit slot value

def kron(p):  # 64-bit slots, coefficient 0 in the top slot (MSB-first)
    return int.from_bytes(b"".join(c.to_bytes(8, "big") for c in p), "big")

def kron_extract(w_int):
    """511-slot product/sum -> negacyclic fold, as done on-chain: pad to
    4096 B; convolution slot k at bytes [8k+8, 8k+16)."""
    pb = w_int.to_bytes(4096, "big")
    conv = [int.from_bytes(pb[8 * k + 8:8 * k + 16], "big")
            for k in range(511)] + [0]
    return [(conv[k] + KQBIG - conv[k + 256]) % Q for k in range(N)]

def decode_z(sig):
    out = []
    for i in range(L):
        p = simple_bitunpack(sig[32 + 576 * i:32 + 576 * (i + 1)], 18)
        for stored in p:
            if stored <= BETA or stored >= 2 * GAMMA1 - BETA:
                return None  # ||z||inf >= gamma1 - beta
        out.append([(GAMMA1 - stored) % Q for stored in p])
    return out

def decode_hints(sig):
    y = sig[32 + 2304:]
    assert len(y) == OMEGA + K
    hs = []
    idx = 0
    for i in range(K):
        end = y[OMEGA + i]
        if end < idx or end > OMEGA:
            return None
        first = idx
        while idx < end:
            if idx > first and y[idx] <= y[idx - 1]:
                return None  # positions must be strictly increasing
            idx += 1
        hs.append((first, end))
    if any(y[j] != 0 for j in range(idx, OMEGA)):
        return None  # unused position bytes must be zero
    return hs

def verify(msg, sig, pk, precomputed_a=None):
    if len(pk) != 1312 or len(sig) != 2420:
        return False
    rho = pk[:32]
    t1 = [simple_bitunpack(pk[32 + 320 * i:32 + 320 * (i + 1)], 10)
          for i in range(K)]
    tr = H(pk)
    mu = H(tr + msg)
    c_tilde = sig[:32]
    z = decode_z(sig)
    hs = decode_hints(sig)
    if z is None or hs is None:
        return False
    c = sample_in_ball(c_tilde)
    negc = [(-x) % Q for x in c]
    A = precomputed_a or expand_a(rho)
    hint_bytes = sig[32 + 2304:]
    w1_parts = []
    for i in range(K):
        w_int = kron(negc) * kron([c_ << D for c_ in t1[i]])
        for j in range(L):
            w_int += kron(A[i][j]) * kron(z[j])
        wp = kron_extract(w_int)
        # independent check of the Kronecker path
        ref = [0] * N
        for j in range(L):
            ref = padd(ref, pmul(A[i][j], z[j]))
        ref = psub(ref, pmul([x % Q for x in c], [c_ << D for c_ in t1[i]]))
        assert wp == ref, "kronecker != schoolbook"
        first, end = hs[i]
        ptr = first
        w1 = []
        for k in range(N):
            hbit = 0
            if ptr < end and hint_bytes[ptr] == k:
                hbit = 1
                ptr += 1
            w1.append(use_hint(hbit, wp[k]))
        if ptr != end:
            return False  # unused hint positions in range
        w1_parts.append(w1)
    return H(mu + w1_encode(w1_parts)) == c_tilde

# ------------------------------ vectors ----------------------------------

def emit():
    msg = H(b"mldsa-poc transaction body")
    msg_long = b"mldsa-poc long message " * 4 + b"(tail)"  # 96+6 B

    pk, A, s1, s2, t0, t1 = keygen(b"k1")
    sig, att = sign(msg, pk, A, s1, s2, t0)
    print(f"vector 1: {att} signing attempt(s)")
    assert verify(msg, sig, pk)
    assert verify(msg, sig, pk, precomputed_a=A)
    assert not verify(H(b"other"), sig, pk)
    tampered = sig[:100] + bytes([sig[100] ^ 1]) + sig[101:]
    assert not verify(msg, tampered, pk)

    pk2, A2, s12, s22, t02, _ = keygen(b"k2")
    sig2, att2 = sign(msg_long, pk2, A2, s12, s22, t02)
    print(f"vector 2: {att2} signing attempt(s)")
    assert verify(msg_long, sig2, pk2)
    assert not verify(msg, sig, pk2)  # wrong pk

    # z range reject: force first 18-bit field to 0 => z_0 = gamma1
    zb = bytearray(sig)
    zb[32] = 0
    zb[33] = 0
    zb[34] &= 0xFC
    sig_bad_z = bytes(zb)
    assert not verify(msg, sig_bad_z, pk)

    # hint canonicality rejects
    hb = bytearray(sig)
    hb[32 + 2304 + OMEGA] = OMEGA + 1  # count > omega
    sig_bad_hint_count = bytes(hb)
    assert not verify(msg, sig_bad_hint_count, pk)

    nhints = sig[32 + 2304 + OMEGA + K - 1]
    assert nhints < OMEGA, "need a zero padding byte to poke"
    pb = bytearray(sig)
    pb[32 + 2304 + nhints] = 1  # nonzero unused position byte
    sig_bad_hint_pad = bytes(pb)
    assert not verify(msg, sig_bad_hint_pad, pk)

    sig_bad_hint_order = None
    y = sig[32 + 2304:]
    if y[OMEGA] >= 2:  # >= 2 hints in poly 0: swap them
        ob = bytearray(sig)
        ob[32 + 2304], ob[32 + 2304 + 1] = y[1], y[0]
        sig_bad_hint_order = bytes(ob)
        assert not verify(msg, sig_bad_hint_order, pk)
    else:
        print("note: <2 hints in poly 0, skipping order-reject vector")

    # precomputed A in on-chain slot form: 16 polys x 2048 B, order [i][j]
    a_packed = b"".join(
        b"".join(c.to_bytes(8, "big") for c in A[i][j])
        for i in range(K) for j in range(L))
    assert len(a_packed) == 32768

    total_hints = sum(e - s for s, e in decode_hints(sig))
    print(f"mldsa: pk={len(pk)} B, sig={len(sig)} B, hints={total_hints}, "
          f"|z|max={max(infnorm([(GAMMA1 - s_) % Q for s_ in simple_bitunpack(sig[32 + 576 * i:32 + 576 * (i + 1)], 18)]) for i in range(L))}")

    parts = [f'''//// Auto-generated by gen_vectors.py — do not edit.

pub const msg: ByteArray = #"{msg.hex()}"

pub const msg_long: ByteArray = #"{msg_long.hex()}"

pub const pk: ByteArray =
  #"{pk.hex()}"

pub const sig: ByteArray =
  #"{sig.hex()}"

pub const pk_long: ByteArray =
  #"{pk2.hex()}"

pub const sig_long: ByteArray =
  #"{sig2.hex()}"

pub const sig_bad_z: ByteArray =
  #"{sig_bad_z.hex()}"

pub const sig_bad_hint_count: ByteArray =
  #"{sig_bad_hint_count.hex()}"

pub const sig_bad_hint_pad: ByteArray =
  #"{sig_bad_hint_pad.hex()}"

pub const a_packed: ByteArray =
  #"{a_packed.hex()}"
''']
    if sig_bad_hint_order:
        parts.append(f'''
pub const sig_bad_hint_order: ByteArray =
  #"{sig_bad_hint_order.hex()}"
''')
    (LIB / "vectors_mldsa.ak").write_text("".join(parts), encoding="utf-8")

if __name__ == "__main__":
    LIB.mkdir(exist_ok=True)
    emit()
