#!/usr/bin/env python3
"""Generate synthetic Falcon-512 verification-path vectors as an Aiken
module: lib/vectors_falcon.ak.

Vectors are *synthetic*: (s1, s2) are sampled short at the Falcon-512
sigma, c = HashToPoint(salt || msg), and h is solved as (c - s1) / s2 in
the NTT domain, so (pk, sig, msg) satisfies exactly the equation a Falcon
verifier checks — without running the (complex, FFT-sampler) signing
algorithm. The public key has no NTRU trapdoor; a verifier cannot tell
and does not need to. HashToPoint uses a blake2b-256 counter XOF instead
of SHAKE-256 (Plutus V3 has no SHAKE builtin) — the ONE structural
deviation, mirrored exactly on-chain (see lib/falcon.ak); the 16-bit
rejection sampling (accept t < 5q, c_i = t mod q) is the spec's.

Wire formats are the reference implementation's:
  pk  = 0x09 || modq_encode(h)                                (897 B)
  sig = 0x39 || salt (40 B) || comp_encode(s2), zero-padded   (666 B,
        FALCON_SIG_PADDED_SIZE(9))

Self-check: every emitted vector is run through verify(), an exact Python
mirror of the on-chain verifier — including the Kronecker-substitution
product route and its 64-bit slot layout — and cross-checked against an
independent NTT negacyclic product.
"""
import hashlib
import random
from pathlib import Path

Q, N, BETA2 = 12289, 512, 34034726
KQ = 65536 // Q * Q  # 61445: hash-to-point rejection bound (5q)
SIGMA = 165.736617183  # Falcon-512 sigma
LIB = Path(__file__).parent / "lib"
H = lambda b: hashlib.blake2b(b, digest_size=32).digest()
rng = random.Random("falcon-poc")

# ------------- number theory mod q: x^512 + 1 splits completely ----------

def _psi():
    for g in range(2, Q):
        if pow(g, (Q - 1) // 2, Q) != 1 and pow(g, (Q - 1) // 3, Q) != 1:
            return pow(g, (Q - 1) // (2 * N), Q)  # order 2N

PSI = _psi()
PSI_INV = pow(PSI, Q - 2, Q)
N_INV = pow(N, Q - 2, Q)
ROOTS = [pow(PSI, 2 * j + 1, Q) for j in range(N)]  # roots of x^N + 1

def _horner(a, x):
    acc = 0
    for c in reversed(a):
        acc = (acc * x + c) % Q
    return acc

def ntt(a):  # evaluations at the roots (O(n^2); ~0.1 s, fine here)
    return [_horner(a, r) for r in ROOTS]

def intt(ah):
    return [_horner(ah, pow(PSI_INV, 2 * k, Q)) * pow(PSI_INV, k, Q)
            * N_INV % Q for k in range(N)]

def negacyclic_mul(a, b):  # independent check for the Kronecker route
    ah, bh = ntt(a), ntt(b)
    return intt([x * y % Q for x, y in zip(ah, bh)])

# ------------------------- hash to point ---------------------------------

def hash_to_point(salt, msg):
    seed = H(salt + msg)
    out, ctr, buf = [], 0, b""
    while len(out) < N:
        if not buf:
            buf = H(seed + ctr.to_bytes(4, "big"))
            ctr += 1
        t = int.from_bytes(buf[:2], "big")
        buf = buf[2:]
        if t < KQ:
            out.append(t % Q)
    return out

# --------------------------- wire formats --------------------------------

def modq_encode(h):
    acc = bits = 0
    out = bytearray([0x09])
    for c in h:
        assert 0 <= c < Q
        acc = acc << 14 | c
        bits += 14
        while bits >= 8:
            bits -= 8
            out.append(acc >> bits & 0xFF)
    assert bits == 0 and len(out) == 897
    return bytes(out)

def comp_encode(s2, flip_sign_at=None):
    """Reference comp_encode: sign bit, 7 low bits, unary high part.
    Returns (625-byte zero-padded body, used bytes), or None if oversize."""
    acc = bits = 0
    out = bytearray()
    for i, x in enumerate(s2):
        assert -2047 <= x <= 2047
        s, m = (1, -x) if x < 0 else (0, x)
        if i == flip_sign_at:
            assert m == 0
            s = 1  # craft an invalid "minus zero"
        acc = acc << 1 | s
        acc = acc << 7 | m & 127
        acc = acc << (m >> 7) + 1 | 1
        bits += 9 + (m >> 7)
        while bits >= 8:
            bits -= 8
            out.append(acc >> bits & 0xFF)
    if bits:
        out.append(acc << 8 - bits & 0xFF)
    if len(out) > 625:
        return None
    return bytes(out) + b"\x00" * (625 - len(out)), len(out)

# ----------- verifier: exact mirror of lib/falcon.ak ---------------------

def modq_decode(pk):
    acc = bits = 0
    out = []
    for byte in pk[1:]:
        acc = acc << 8 | byte
        bits += 8
        if bits >= 14:
            bits -= 14
            v = acc >> bits
            acc &= (1 << bits) - 1
            if v >= Q:
                return None
            out.append(v)
    return out if len(out) == N else None

def comp_decode(sig):
    body, pos = sig[41:], 0
    acc = bits = 0
    out = []
    def bit():
        nonlocal acc, bits, pos
        if bits == 0:
            if pos == len(body):
                return None
            acc, bits, pos = body[pos], 8, pos + 1
        bits -= 1
        b = acc >> bits
        acc &= (1 << bits) - 1
        return b
    for _ in range(N):
        s = bit()
        low = 0
        for _ in range(7):
            b = bit()
            if b is None:
                return None
            low = low << 1 | b
        if s is None:
            return None
        k = 0
        while True:
            b = bit()
            if b is None or k > 15:
                return None
            if b:
                break
            k += 1
        m = low + 128 * k
        if s == 1 and m == 0:
            return None  # minus zero: non-canonical
        out.append(-m if s else m)
    if acc != 0 or any(body[pos:]):
        return None  # padding must be zero bits/bytes
    return out

def kronecker_mul(a, b):
    """The on-chain product route: 40-bit slots (convolution coefficients
    < 512 * q^2 < 2^37, so slots never carry), one big multiply, negacyclic
    fold c_i - c_{i+512}. Both inputs nonnegative, < q."""
    A = int.from_bytes(b"".join(x.to_bytes(5, "big") for x in a), "big")
    B = int.from_bytes(b"".join(x.to_bytes(5, "big") for x in b), "big")
    pb = (A * B).to_bytes(5120, "big")
    conv = [int.from_bytes(pb[5 * k + 5:5 * k + 10], "big")
            for k in range(1023)] + [0]
    return [(conv[i] - conv[i + 512]) % Q for i in range(N)]

def verify(msg, sig, pk):
    if len(pk) != 897 or pk[0] != 0x09:
        return False
    if len(sig) != 666 or sig[0] != 0x39:
        return False
    h = modq_decode(pk)
    s2 = comp_decode(sig)
    if h is None or s2 is None:
        return False
    c = hash_to_point(sig[1:41], msg)
    s2h = kronecker_mul(h, [x % Q for x in s2])
    assert s2h == negacyclic_mul(h, [x % Q for x in s2]), "kronecker != ntt"
    norm = sum(x * x for x in s2)
    for i in range(N):
        v = (c[i] - s2h[i]) % Q
        norm += (Q - v if v > (Q - 1) // 2 else v) ** 2
    return norm <= BETA2

# --------------------------- vector maker --------------------------------

def sample(sigma):
    return [max(-2047, min(2047, round(rng.gauss(0, sigma)))) for _ in range(N)]

def make_vector(msg, tag, sigma1=SIGMA, want_zero_coeff=False,
                want_pad_slack=False, force=None):
    """Solve h = (c - s1) / s2 mod (x^N + 1, q) for sampled short s1, s2."""
    while True:
        s1, s2 = sample(sigma1), sample(SIGMA)
        if force:
            for idx, val in force.items():
                s2[idx] = val
        if want_zero_coeff and 0 not in s2:
            continue
        s2h = ntt([x % Q for x in s2])
        if 0 in s2h:
            continue  # s2 not invertible mod q
        comp = comp_encode(s2)
        if comp is None or (want_pad_slack and comp[1] > 624):
            continue
        body, used = comp
        salt = (H(tag + b"-salt-a") + H(tag + b"-salt-b"))[:40]
        c = hash_to_point(salt, msg)
        ch, s1h = ntt(c), ntt([x % Q for x in s1])
        hh = [(ch[j] - s1h[j]) * pow(s2h[j], Q - 2, Q) % Q for j in range(N)]
        h = intt(hh)
        pk = modq_encode(h)
        sig = bytes([0x39]) + salt + body
        norm = sum(x * x for x in s1) + sum(x * x for x in s2)
        return pk, sig, s1, s2, salt, norm, used

def falcon():
    msg = H(b"falcon-poc transaction body")
    msg_long = b"falcon-poc long message " * 4 + b"(tail)"  # 102 B

    # valid vector; needs a zero s2 coefficient (for the minus-zero test)
    # and >= 1 pure padding byte (for the inline padding-tamper test)
    pk, sig, s1, s2, salt, norm, used = make_vector(
        msg, b"v1", want_zero_coeff=True, want_pad_slack=True)
    assert norm <= BETA2 and used <= 624
    assert verify(msg, sig, pk)
    assert not verify(H(b"other msg"), sig, pk)
    tampered = sig[:41] + bytes([sig[41] ^ 0x40]) + sig[42:]
    assert not verify(msg, tampered, pk)

    # same key material, sign bit flipped on a zero coefficient:
    # decodes to the same s2 numerically, but is non-canonical => reject
    zi = s2.index(0)
    body_mz, _ = comp_encode(s2, flip_sign_at=zi)
    sig_minus_zero = bytes([0x39]) + salt + body_mz
    assert not verify(msg, sig_minus_zero, pk)

    # long (non-digest) message
    pk_long, sig_long, *_ = make_vector(msg_long, b"v2")
    assert verify(msg_long, sig_long, pk_long)
    assert not verify(msg, sig_long, pk_long)  # wrong msg
    assert not verify(msg, sig, pk_long)       # wrong pk for sig

    # valid signature with |s2| coefficients >= 1024: their unary parts run
    # past the first 8-bit lookahead window, exercising the decoder's
    # continuation path (never hit by honest sigma = 165.7 signatures)
    pk_bc, sig_bc, _, s2_bc, *_ = make_vector(
        msg, b"v4", force={137: -1500, 300: 1201})
    assert min(s2_bc) <= -1024 and max(s2_bc) >= 1024
    assert verify(msg, sig_bc, pk_bc)

    # handcrafted first coefficient with a 16-zero unary run (|coeff| would
    # exceed 2047): the decoder must reject, as the reference does
    body_uo = bytes([0x00, 0x00, 0x00, 0x80]) + b"\x00" * 621
    sig_unary_overflow = sig[:41] + body_uo
    assert not verify(msg, sig_unary_overflow, pk)

    # equation holds but ||(s1, s2)||^2 > beta^2: s1 sampled wide.
    # only s2 is encoded, so the signature still fits the padded format.
    while True:
        pk_bn, sig_bn, s1_bn, s2_bn, *_ = make_vector(msg, b"v3", sigma1=260)
        norm_bn = sum(x * x for x in s1_bn) + sum(x * x for x in s2_bn)
        if norm_bn > BETA2:
            break
    assert not verify(msg, sig_bn, pk_bn)

    (LIB / "vectors_falcon.ak").write_text(
        f'''//// Auto-generated by gen_vectors.py — do not edit.

pub const msg: ByteArray = #"{msg.hex()}"

pub const msg_long: ByteArray = #"{msg_long.hex()}"

pub const pk: ByteArray =
  #"{pk.hex()}"

pub const sig: ByteArray =
  #"{sig.hex()}"

pub const sig_minus_zero: ByteArray =
  #"{sig_minus_zero.hex()}"

pub const pk_long: ByteArray =
  #"{pk_long.hex()}"

pub const sig_long: ByteArray =
  #"{sig_long.hex()}"

pub const pk_bignorm: ByteArray =
  #"{pk_bn.hex()}"

pub const sig_bignorm: ByteArray =
  #"{sig_bn.hex()}"

pub const pk_bigcoeff: ByteArray =
  #"{pk_bc.hex()}"

pub const sig_bigcoeff: ByteArray =
  #"{sig_bc.hex()}"

pub const sig_unary_overflow: ByteArray =
  #"{sig_unary_overflow.hex()}"
''', encoding="utf-8")
    print(f"falcon: pk={len(pk)} B, sig={len(sig)} B, "
          f"norm^2={norm} (bound {BETA2}), comp used={used} B, "
          f"bignorm^2={norm_bn}")

if __name__ == "__main__":
    LIB.mkdir(exist_ok=True)
    falcon()
