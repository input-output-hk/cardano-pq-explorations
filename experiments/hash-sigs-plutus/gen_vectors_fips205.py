#!/usr/bin/env python3
"""Faithful FIPS 205 SLH-DSA-SHA2-128s (keygen / sign / verify, internal +
pure-external interfaces), an ACVP conformance runner, and the generator
for lib/slhdsa/vectors_fips.ak (consumed by lib/slhdsa/fips.ak tests).

Unlike gen_vectors.py's slhdsa() (which mirrors the *simplified* PoC), this
module implements the standard exactly: 32-byte ADRS compressed to 22 bytes,
thash = Trunc_16(SHA-256(PK.seed || toByte(0,48) || ADRS^c || M)), H_msg via
MGF1-SHA-256, PRF_msg via HMAC-SHA-256, FIPS 205 base_2b digit/checksum
encoding, and the exact signature layout (7,856 B).

Run without arguments to (re)generate lib/slhdsa/vectors_fips.ak — a
locally-signed 32-byte-message vector for cost measurement (not checked in,
like the other vectors_*.ak; ~10 s, all off-chain as in real SLH-DSA).

Run with a directory holding the NIST ACVP-Server KAT files
    SLH-DSA-keyGen-FIPS205/internalProjection.json  -> slhdsa_keygen.json
    SLH-DSA-sigGen-FIPS205/internalProjection.json  -> slhdsa_siggen.json
    SLH-DSA-sigVer-FIPS205/internalProjection.json  -> slhdsa_sigver.json
(from github.com/usnistgov/ACVP-Server, gen-val/json-files) to additionally
run the full conformance suite — every SLH-DSA-SHA2-128s test group for the
internal and external-pure interfaces (preHash groups are out of scope
here) — and regenerate lib/slhdsa/vectors_reference.ak (checked in),
which tests every supported sigVer sample against its published result.
Use --sigver FILE to regenerate just those Aiken tests.

Usage: python3 gen_vectors_fips205.py [acvp_json_dir | --sigver FILE]
"""
import argparse
import hashlib
import hmac as hmac_mod
import json
from pathlib import Path

LIB = Path(__file__).parent / "lib"

# ---- SLH-DSA-SHA2-128s parameters (FIPS 205 Table 2) ----
N = 16
H_TOTAL = 63
D = 7
HP = 9          # h' = h/d
A = 12
K = 14
W = 16          # lg_w = 4
LEN1, LEN2, LEN = 32, 3, 35
MDLEN = 30      # m = ceil(k*a/8) + ceil((h-h/d)/8) + ceil(h/d/8) = 21+7+2
SIG_BYTES = N * (1 + K * (1 + A) + D * (LEN + HP))  # 7,856

# ADRS types (FIPS 205 section 4.2)
WOTS_HASH, WOTS_PK, TREE, FORS_TREE, FORS_ROOTS, WOTS_PRF, FORS_PRF = range(7)

ZERO48 = bytes(48)
sha = lambda b: hashlib.sha256(b).digest()


class ADRS:
    """32-byte hypertree address (FIPS 205 section 4.2/4.3)."""
    __slots__ = ("a",)

    def __init__(self):
        self.a = bytearray(32)

    def copy(self):
        n = ADRS()
        n.a = bytearray(self.a)
        return n

    def _w(self, off, val, size=4):
        self.a[off:off + size] = val.to_bytes(size, "big")

    def set_layer(self, v): self._w(0, v)
    def set_tree(self, v): self._w(4, v, 12)

    def set_type_clear(self, y):
        self._w(16, y)
        self.a[20:32] = bytes(12)

    def set_kp(self, v): self._w(20, v)
    def get_kp(self): return int.from_bytes(self.a[20:24], "big")
    def set_chain(self, v): self._w(24, v)       # == set_tree_height
    def set_hash(self, v): self._w(28, v)        # == set_tree_index
    set_tree_height = set_chain
    set_tree_index = set_hash
    def get_tree_index(self): return int.from_bytes(self.a[28:32], "big")

    def comp(self):
        """Compressed 22-byte form for the SHA2 instantiation:
        layer[3] || tree[8:16] || type[19] || words[20:32]."""
        a = self.a
        return bytes(a[3:4] + a[8:16] + a[19:20] + a[20:32])


# ---- SHA2 category-1 functions (FIPS 205 section 11.2.1) ----

def thash(pkseed, adrs, data):
    """F / H / T_l / PRF: Trunc_16(SHA-256(PK.seed || toByte(0,48) ||
    ADRS^c || data)) — the 48-byte pad fills the first SHA-256 block."""
    return sha(pkseed + ZERO48 + adrs.comp() + data)[:N]


def prf_msg(skprf, opt_rand, m):
    return hmac_mod.new(skprf, opt_rand + m, hashlib.sha256).digest()[:N]


def h_msg(r, pkseed, pkroot, m):
    seed = r + pkseed + sha(r + pkseed + pkroot + m)
    out = b""
    for c in range((MDLEN + 31) // 32):  # MGF1-SHA-256
        out += sha(seed + c.to_bytes(4, "big"))
    return out[:MDLEN]


# ---- digit encoding (FIPS 205 Algorithm 4 + section 5) ----

def base_2b(x, b, out_len):
    in_i = bits = total = 0
    out = []
    for _ in range(out_len):
        while bits < b:
            total = (total << 8) + x[in_i]
            in_i += 1
            bits += 8
        bits -= b
        out.append((total >> bits) & ((1 << b) - 1))
    return out


def wots_digits(m):
    msg = base_2b(m, 4, LEN1)
    csum = sum(W - 1 - v for v in msg)
    # csum << ((8 - (LEN2*lg_w mod 8)) mod 8) = csum << 4, in 2 bytes
    return msg + base_2b((csum << 4).to_bytes(2, "big"), 4, LEN2)


# ---- WOTS+ (FIPS 205 section 5) ----

def chain(x, start, steps, pkseed, adrs):
    for j in range(start, start + steps):
        adrs.set_hash(j)
        x = thash(pkseed, adrs, x)
    return x


def wots_pk_from_sig(sig, m, pkseed, adrs):
    """Algorithm 8. adrs: type WOTS_HASH, key pair set."""
    d = wots_digits(m)
    tmp = b""
    for i in range(LEN):
        adrs.set_chain(i)
        tmp += chain(sig[i * N:(i + 1) * N], d[i], W - 1 - d[i], pkseed, adrs)
    wpk = adrs.copy()
    wpk.set_type_clear(WOTS_PK)
    wpk.set_kp(adrs.get_kp())
    return thash(pkseed, wpk, tmp)


def wots_leaf_and_sks(skseed, pkseed, adrs):
    """wots_pkGen (Algorithm 6): returns (compressed pk = XMSS leaf, chain sks).
    adrs: type WOTS_HASH, key pair set."""
    skadrs = adrs.copy()
    skadrs.set_type_clear(WOTS_PRF)
    skadrs.set_kp(adrs.get_kp())
    sks, tmp = [], b""
    for i in range(LEN):
        skadrs.set_chain(i)
        sk = sha(pkseed + ZERO48 + skadrs.comp() + skseed)[:N]  # PRF
        sks.append(sk)
        adrs.set_chain(i)
        tmp += chain(sk, 0, W - 1, pkseed, adrs)
    wpk = adrs.copy()
    wpk.set_type_clear(WOTS_PK)
    wpk.set_kp(adrs.get_kp())
    return thash(pkseed, wpk, tmp), sks


# ---- XMSS trees (FIPS 205 section 6) ----

def xmss_tree(skseed, pkseed, layer, tree):
    """All levels of one XMSS tree; levels[0] = leaves, plus per-leaf WOTS sks."""
    leaves, all_sks = [], []
    for i in range(1 << HP):
        adrs = ADRS()
        adrs.set_layer(layer)
        adrs.set_tree(tree)
        adrs.set_type_clear(WOTS_HASH)
        adrs.set_kp(i)
        leaf, sks = wots_leaf_and_sks(skseed, pkseed, adrs)
        leaves.append(leaf)
        all_sks.append(sks)
    levels = [leaves]
    for z in range(1, HP + 1):
        prev, cur = levels[-1], []
        for i in range(len(prev) // 2):
            adrs = ADRS()
            adrs.set_layer(layer)
            adrs.set_tree(tree)
            adrs.set_type_clear(TREE)
            adrs.set_tree_height(z)
            adrs.set_tree_index(i)
            cur.append(thash(pkseed, adrs, prev[2 * i] + prev[2 * i + 1]))
        levels.append(cur)
    return levels, all_sks


def xmss_sign(m, skseed, idx, pkseed, layer, tree):
    levels, all_sks = xmss_tree(skseed, pkseed, layer, tree)
    d = wots_digits(m)
    adrs = ADRS()
    adrs.set_layer(layer)
    adrs.set_tree(tree)
    adrs.set_type_clear(WOTS_HASH)
    adrs.set_kp(idx)
    wsig = b""
    for i in range(LEN):
        adrs.set_chain(i)
        wsig += chain(all_sks[idx][i], 0, d[i], pkseed, adrs)
    auth = b"".join(levels[z][(idx >> z) ^ 1] for z in range(HP))
    return wsig + auth, levels[HP][0]


def xmss_pk_from_sig(idx, sig_xmss, m, pkseed, layer, tree):
    """Algorithm 10."""
    adrs = ADRS()
    adrs.set_layer(layer)
    adrs.set_tree(tree)
    adrs.set_type_clear(WOTS_HASH)
    adrs.set_kp(idx)
    node = wots_pk_from_sig(sig_xmss[:LEN * N], m, pkseed, adrs)
    adrs.set_type_clear(TREE)
    adrs.set_tree_index(idx)
    for z in range(HP):
        sib = sig_xmss[(LEN + z) * N:(LEN + z + 1) * N]
        adrs.set_tree_height(z + 1)
        if (idx >> z) % 2 == 0:
            adrs.set_tree_index(adrs.get_tree_index() // 2)
            node = thash(pkseed, adrs, node + sib)
        else:
            adrs.set_tree_index((adrs.get_tree_index() - 1) // 2)
            node = thash(pkseed, adrs, sib + node)
    return node


# ---- FORS (FIPS 205 section 8) ----

def fors_sk(skseed, pkseed, base_adrs, idx):
    """Algorithm 14. base_adrs: type FORS_TREE, layer 0, tree/keypair set."""
    skadrs = base_adrs.copy()
    skadrs.set_type_clear(FORS_PRF)
    skadrs.set_kp(base_adrs.get_kp())
    skadrs.set_tree_height(0)
    skadrs.set_tree_index(idx)
    return sha(pkseed + ZERO48 + skadrs.comp() + skseed)[:N]


def fors_sign(md, skseed, pkseed, base_adrs):
    indices = base_2b(md, A, K)
    sig = b""
    for i in range(K):
        # build tree i completely (2^a leaves)
        adrs = base_adrs.copy()
        leaves = []
        for j in range(1 << A):
            gi = (i << A) + j
            sk = fors_sk(skseed, pkseed, base_adrs, gi)
            adrs.set_tree_height(0)
            adrs.set_tree_index(gi)
            leaves.append(thash(pkseed, adrs, sk))
        levels = [leaves]
        for z in range(1, A + 1):
            prev, cur = levels[-1], []
            for j in range(len(prev) // 2):
                adrs.set_tree_height(z)
                adrs.set_tree_index((i << (A - z)) + j)
                cur.append(thash(pkseed, adrs, prev[2 * j] + prev[2 * j + 1]))
            levels.append(cur)
        sig += fors_sk(skseed, pkseed, base_adrs, (i << A) + indices[i])
        sig += b"".join(levels[z][(indices[i] >> z) ^ 1] for z in range(A))
    return sig


def fors_pk_from_sig(sig_fors, md, pkseed, base_adrs):
    """Algorithm 17. base_adrs: type FORS_TREE, layer 0, tree/keypair set."""
    indices = base_2b(md, A, K)
    adrs = base_adrs.copy()
    roots = b""
    for i in range(K):
        blk = sig_fors[i * (A + 1) * N:(i + 1) * (A + 1) * N]
        sk, auth = blk[:N], blk[N:]
        adrs.set_tree_height(0)
        adrs.set_tree_index((i << A) + indices[i])
        node = thash(pkseed, adrs, sk)
        for j in range(A):
            sib = auth[j * N:(j + 1) * N]
            adrs.set_tree_height(j + 1)
            if (indices[i] >> j) % 2 == 0:
                adrs.set_tree_index(adrs.get_tree_index() // 2)
                node = thash(pkseed, adrs, node + sib)
            else:
                adrs.set_tree_index((adrs.get_tree_index() - 1) // 2)
                node = thash(pkseed, adrs, sib + node)
        roots += node
    fpk = base_adrs.copy()
    fpk.set_type_clear(FORS_ROOTS)
    fpk.set_kp(base_adrs.get_kp())
    return thash(pkseed, fpk, roots)


# ---- top-level internal functions (FIPS 205 section 9/10) ----

def split_digest(digest):
    md = digest[:21]
    idx_tree = int.from_bytes(digest[21:28], "big") % (1 << (H_TOTAL - HP))
    idx_leaf = int.from_bytes(digest[28:30], "big") % (1 << HP)
    return md, idx_tree, idx_leaf


def keygen_root(skseed, pkseed):
    levels, _ = xmss_tree(skseed, pkseed, D - 1, 0)
    return levels[HP][0]


def sign_internal(m, skseed, skprf, pkseed, pkroot, addrnd=None):
    """Algorithm 19; addrnd=None -> deterministic (opt_rand = PK.seed)."""
    r = prf_msg(skprf, addrnd if addrnd is not None else pkseed, m)
    md, idx_tree, idx_leaf = split_digest(h_msg(r, pkseed, pkroot, m))
    base = ADRS()
    base.set_tree(idx_tree)
    base.set_type_clear(FORS_TREE)
    base.set_kp(idx_leaf)
    sig_fors = fors_sign(md, skseed, pkseed, base)
    node = fors_pk_from_sig(sig_fors, md, pkseed, base)
    sig_ht = b""
    for layer in range(D):
        leaf = idx_leaf if layer == 0 else idx_tree % (1 << HP)
        if layer > 0:
            idx_tree >>= HP
        sig_x, root = xmss_sign(node, skseed, leaf, pkseed, layer, idx_tree)
        sig_ht += sig_x
        node = root
    assert node == pkroot, "sign self-check failed"
    return r + sig_fors + sig_ht


def verify_internal(m, sig, pkseed, pkroot):
    """Algorithm 20."""
    if len(sig) != SIG_BYTES:
        return False
    r, sig_fors = sig[:N], sig[N:N + K * (1 + A) * N]
    sig_ht = sig[N + K * (1 + A) * N:]
    md, idx_tree, idx_leaf = split_digest(h_msg(r, pkseed, pkroot, m))
    base = ADRS()
    base.set_tree(idx_tree)
    base.set_type_clear(FORS_TREE)
    base.set_kp(idx_leaf)
    node = fors_pk_from_sig(sig_fors, md, pkseed, base)
    for layer in range(D):
        blk = sig_ht[layer * (LEN + HP) * N:(layer + 1) * (LEN + HP) * N]
        node = xmss_pk_from_sig(idx_leaf, blk, node, pkseed, layer, idx_tree)
        idx_leaf = idx_tree % (1 << HP)
        idx_tree >>= HP
    return node == pkroot


def pure_m(m, ctx):
    assert len(ctx) <= 255
    return b"\x00" + bytes([len(ctx)]) + ctx + m


def chain_steps(m, sig, pkseed, pkroot):
    """Verifier WOTS chain steps for this (msg, sig) — the cost driver."""
    r = sig[:N]
    md, idx_tree, idx_leaf = split_digest(h_msg(r, pkseed, pkroot, m))
    base = ADRS()
    base.set_tree(idx_tree)
    base.set_type_clear(FORS_TREE)
    base.set_kp(idx_leaf)
    node = fors_pk_from_sig(sig[N:N + K * (1 + A) * N], md, pkseed, base)
    sig_ht = sig[N + K * (1 + A) * N:]
    total = 0
    for layer in range(D):
        total += sum(W - 1 - v for v in wots_digits(node))
        blk = sig_ht[layer * (LEN + HP) * N:(layer + 1) * (LEN + HP) * N]
        node = xmss_pk_from_sig(idx_leaf, blk, node, pkseed, layer, idx_tree)
        idx_leaf = idx_tree % (1 << HP)
        idx_tree >>= HP
    return total


# ---- ACVP conformance ----

def acvp(acvp_dir):
    d = Path(acvp_dir)
    pset = "SLH-DSA-SHA2-128s"

    kg = json.loads((d / "slhdsa_keygen.json").read_text())
    n = 0
    for g in kg["testGroups"]:
        if g["parameterSet"] != pset:
            continue
        for t in g["tests"]:
            pkseed = bytes.fromhex(t["pkSeed"])
            root = keygen_root(bytes.fromhex(t["skSeed"]), pkseed)
            assert pkseed + root == bytes.fromhex(t["pk"]), f"keyGen tc{t['tcId']}"
            n += 1
    print(f"ACVP keyGen {pset}: {n}/{n} ok")

    sg = json.loads((d / "slhdsa_siggen.json").read_text())
    for g in sg["testGroups"]:
        if g["parameterSet"] != pset or g.get("preHash") == "preHash":
            continue
        internal = g["signatureInterface"] == "internal"
        n = 0
        for t in g["tests"]:
            sk = bytes.fromhex(t["sk"])
            skseed, skprf, pkseed, pkroot = sk[:16], sk[16:32], sk[32:48], sk[48:64]
            m = bytes.fromhex(t["message"])
            if not internal:
                m = pure_m(m, bytes.fromhex(t.get("context", "")))
            addrnd = (bytes.fromhex(t["additionalRandomness"])
                      if "additionalRandomness" in t else None)
            sig = sign_internal(m, skseed, skprf, pkseed, pkroot, addrnd)
            assert sig == bytes.fromhex(t["signature"]), f"sigGen tc{t['tcId']}"
            n += 1
        kind = "internal" if internal else "external-pure"
        det = "det" if g["deterministic"] else "nondet"
        print(f"ACVP sigGen {pset} tg{g['tgId']} ({kind}, {det}): {n}/{n} ok")

    emit_reference(d / "slhdsa_sigver.json")


def emit_reference(path):
    source = path.read_bytes()
    sv = json.loads(source)
    if (sv["algorithm"], sv["mode"], sv["revision"]) != ("SLH-DSA", "sigVer", "FIPS205"):
        raise ValueError("expected a FIPS 205 SLH-DSA sigVer projection")
    tests = []
    outcomes = {"internal": set(), "pure": set()}
    for group in sv["testGroups"]:
        if group["parameterSet"] != "SLH-DSA-SHA2-128s":
            continue
        if group["signatureInterface"] == "internal":
            interface = "internal"
        elif group["signatureInterface"] == "external" and group["preHash"] == "pure":
            interface = "pure"
        else:
            continue
        for case in group["tests"]:
            pk = bytes.fromhex(case["pk"])
            message = bytes.fromhex(case["message"])
            signature = bytes.fromhex(case["signature"])
            expected = case["testPassed"]
            case_id = case["tcId"]
            if type(expected) is not bool or len(pk) != 2 * N:
                raise ValueError(f"malformed sigVer tc{case_id}")
            inputs = [message]
            if interface == "pure":
                ctx = bytes.fromhex(case["context"])
                inputs.append(ctx)
                message = pure_m(message, ctx)
            if verify_internal(message, signature, pk[:N], pk[N:]) != expected:
                raise ValueError(f"Python verification disagrees with NIST for tc{case_id}")

            inputs.extend([signature, pk[:N], pk[N:]])
            verifier = "verify_internal" if interface == "internal" else "verify"
            arguments = "".join(f'    #"{value.hex()}",\n' for value in inputs)
            tests.append(
                f'// NIST group {group["tgId"]}: {case["reason"]}\n'
                f'test acvp_{interface}_tc{case_id}() {{\n'
                f'  fips.{verifier}(\n{arguments}  ) == {expected}\n'
                '}\n'
            )
            outcomes[interface].add(expected)
    if any(values != {True, False} for values in outcomes.values()):
        raise ValueError("expected both valid and invalid cases for each interface")
    header = (
        "//// Generated from the NIST ACVP SLH-DSA-sigVer-FIPS205 sample.\n"
        f"//// internalProjection.json SHA-256: {hashlib.sha256(source).hexdigest()}\n"
        "//// Regenerate with gen_vectors_fips205.py --sigver FILE.\n\n"
        "use slhdsa/fips\n\n"
    )
    (LIB / "slhdsa" / "vectors_reference.ak").write_text(header + "\n".join(tests), encoding="utf-8")
    print(f"wrote {len(tests)} NIST verification cases to lib/slhdsa/vectors_reference.ak")


# ---- Aiken vector emission ----

def emit_local():
    """Locally-signed vector over a 32-byte tx-body-like message (pure
    interface, empty context) — the headline cost measurement, comparable
    to slhdsa/vectors_simplified.ak's."""
    skseed = hashlib.blake2b(b"slhdsa-fips-poc sk.seed", digest_size=16).digest()
    skprf = hashlib.blake2b(b"slhdsa-fips-poc sk.prf", digest_size=16).digest()
    pkseed = hashlib.blake2b(b"slhdsa-fips-poc pk.seed", digest_size=16).digest()
    pkroot = keygen_root(skseed, pkseed)
    msg = hashlib.blake2b(b"slhdsa-poc transaction body", digest_size=32).digest()
    sig = sign_internal(pure_m(msg, b""), skseed, skprf, pkseed, pkroot)
    assert verify_internal(pure_m(msg, b""), sig, pkseed, pkroot)
    msg_ctx255 = pure_m(msg, bytes(255))
    sig_ctx255 = sign_internal(msg_ctx255, skseed, skprf, pkseed, pkroot)
    assert verify_internal(msg_ctx255, sig_ctx255, pkseed, pkroot)
    steps = chain_steps(pure_m(msg, b""), sig, pkseed, pkroot)

    (LIB / "slhdsa" / "vectors_fips.ak").write_text(f'''//// Auto-generated by gen_vectors_fips205.py — do not edit.

pub const msg: ByteArray = #"{msg.hex()}"

pub const pk_seed: ByteArray = #"{pkseed.hex()}"

pub const pk_root: ByteArray = #"{pkroot.hex()}"

pub const sig: ByteArray =
  #"{sig.hex()}"

pub const sig_ctx255: ByteArray =
  #"{sig_ctx255.hex()}"
''', encoding="utf-8")
    print(f"slhdsa_fips: sig={len(sig)} B; wots chain-steps this vector="
          f"{steps} (expected ~1838, max 3675)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Generate SLH-DSA-SHA2-128s Aiken fixtures")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("acvp_dir", nargs="?", type=Path)
    group.add_argument("--sigver", type=Path, help="regenerate only the NIST verification tests")
    args = parser.parse_args()
    if args.sigver:
        emit_reference(args.sigver)
    else:
        if args.acvp_dir:
            acvp(args.acvp_dir)
        emit_local()
