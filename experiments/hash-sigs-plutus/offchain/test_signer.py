"""Deterministic, PUBLIC test key only. Never use this signer for real funds.

JSON on stdin: {"action": "public-key"} or
{"action": "sign", "message": hex, "pkRoot": hex}.
Uses the existing FIPS 205 pure-interface prototype with empty context.
"""
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from gen_vectors_fips205 import keygen_root, pure_m, sign_internal, verify_internal


def seed(label):
    return hashlib.sha256(b"PUBLIC vault integration test key: " + label).digest()[:16]


request = json.load(sys.stdin)
sk_seed, sk_prf, pk_seed = seed(b"sk.seed"), seed(b"sk.prf"), seed(b"pk.seed")
if request["action"] == "public-key":
    root = keygen_root(sk_seed, pk_seed)
    print(json.dumps({"pkSeed": pk_seed.hex(), "pkRoot": root.hex()}))
elif request["action"] == "sign":
    root = bytes.fromhex(request["pkRoot"])
    message = pure_m(bytes.fromhex(request["message"]), b"")
    signature = sign_internal(message, sk_seed, sk_prf, pk_seed, root)
    assert verify_internal(message, signature, pk_seed, root)
    print(json.dumps({"signature": signature.hex()}))
else:
    raise ValueError("unknown test-signer action")
