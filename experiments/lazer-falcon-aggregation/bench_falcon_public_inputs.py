#!/usr/bin/env python3
"""Run the pinned aggregation demos with real Falcon salt/message targets.

The verifier rebuilds an independent statement from encoded public keys,
salts and a shared 32-byte message. No witness values enter that rebuild.
Run each trial in a fresh process; see run_public_inputs_benchmark.py.
"""

import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import sys
import time


def replace_once(source, old, new):
    if source.count(old) != 1:
        raise ValueError(f"Pinned demo changed: expected one occurrence of {old!r}")
    return source.replace(old, new, 1)


class FalconHash:
    def __init__(self, path):
        self.library = ctypes.CDLL(str(path))
        self.function = self.library.bench_falcon_hash_to_point
        self.function.argtypes = [
            ctypes.POINTER(ctypes.c_uint16), ctypes.c_char_p, ctypes.c_size_t,
            ctypes.c_char_p, ctypes.c_size_t,
        ]
        self.function.restype = ctypes.c_int

    def __call__(self, salt, message):
        output = (ctypes.c_uint16 * 512)()
        result = self.function(output, salt, len(salt), message, len(message))
        if result != 0:
            raise RuntimeError(f"Falcon hash-to-point failed: {result}")
        return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lazer-dir", type=Path, required=True)
    parser.add_argument("--helper", type=Path, required=True)
    parser.add_argument("--demo", choices=["agg_sig", "agg_sig_dec_all"], required=True)
    parser.add_argument("--signers", type=int, choices=[8, 500, 1000], required=True)
    parser.add_argument("--trial", type=int, default=1)
    parser.add_argument("--controls", action="store_true")
    parser.add_argument("--salt-mode", choices=["individual", "common"], default="individual")
    parser.add_argument("--fixture", type=Path,
                        help="Create or reuse synthetic keys and a message for paired trials")
    args = parser.parse_args()
    if args.fixture:
        args.fixture = args.fixture.resolve()
    root = args.lazer_dir.resolve()
    helper_path = args.helper.resolve()
    script_path = root / "python" / "agg_sig" / f"{args.demo}.py"
    source = script_path.read_text()
    source_sha256 = hashlib.sha256(source.encode()).hexdigest()
    hash_target = FalconHash(helper_path)
    sys.path[:0] = [str(root / "python"), str(script_path.parent)]
    os.chdir(script_path.parent)

    import lazer
    import labrados
    import _lazer_cffi

    # Synthetic key fixtures keep public inputs identical between salt modes.
    # They are benchmark data, not a production signing implementation.
    fixture = None
    if args.fixture:
        if not args.fixture.exists():
            keys = []
            for _ in range(args.signers):
                sk, pk, _ = lazer.falcon_keygen()
                keys.append({"secret": bytes(lazer.ffi.buffer(sk.ptr)).hex(),
                             "public": bytes(lazer.ffi.buffer(pk.ptr, 897)).hex()})
            fixture = {"schema_version": 1, "signers": args.signers,
                       "message": os.urandom(32).hex(), "common_salt": os.urandom(40).hex(),
                       "keys": keys}
            args.fixture.parent.mkdir(parents=True, exist_ok=True)
            descriptor = os.open(args.fixture, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            with os.fdopen(descriptor, "w") as output:
                json.dump(fixture, output)
                output.write("\n")
        fixture = json.loads(args.fixture.read_text())
        if (fixture["schema_version"] != 1 or fixture["signers"] != args.signers
                or len(fixture["keys"]) != args.signers):
            raise ValueError("Fixture does not match this batch")
    # Same message models committee members voting on one block hash.
    message = bytes.fromhex(fixture["message"]) if fixture else os.urandom(32)
    common_salt = bytes.fromhex(fixture["common_salt"]) if fixture else os.urandom(40)
    if len(message) != 32 or len(common_salt) != 40:
        raise ValueError("Invalid fixture message or salt length")
    salts = [None] * args.signers
    key_index = 0

    def fixture_keygen():
        nonlocal key_index
        entry = fixture["keys"][key_index]
        key_index += 1
        sk, pk = lazer.falcon_skenc(), lazer.falcon_pkenc()
        secret, public = bytes.fromhex(entry["secret"]), bytes.fromhex(entry["public"])
        if len(secret) != lazer.ffi.sizeof(sk.ptr) or len(public) != 897:
            raise ValueError("Invalid encoded key length in fixture")
        lazer.ffi.memmove(sk.ptr, secret, len(secret))
        lazer.ffi.memmove(pk.ptr, public, len(public))
        return sk, pk, lazer.falcon_decode_pk(pk)

    def target_polynomial(coefficients, ring):
        # Lifting must use the centred representative, as in the upstream demo.
        return lazer.poly_t(ring, [x if x <= 6144 else x - 12289 for x in coefficients])

    def sample_target(index, ring):
        # Common mode keeps the target fixed even across sampling retries.
        # Only one accepted signature per key is used in each batch.
        salt = common_salt if args.salt_mode == "common" else os.urandom(40)
        salts[index] = salt
        return target_polynomial(hash_target(salt, message), ring)

    def verifier_targets(test_salts, msg):
        if len(test_salts) != args.signers or any(len(salt) != 40 for salt in test_salts):
            raise ValueError("Invalid salt input")
        if args.salt_mode == "common":
            if len(set(test_salts)) != 1:
                raise ValueError("Common-salt mode requires one shared salt")
            return [hash_target(test_salts[0], msg)] * len(test_salts)
        return [hash_target(salt, msg) for salt in test_salts]

    # Preserve upstream sampling, rejection, quotient and decomposition logic.
    # Stop before upstream proving so all return values can be checked here.
    source = replace_once(source, "sig_num=2**10", f"sig_num={args.signers}")
    source = replace_once(source, "SAME_KEY=1", "SAME_KEY=0")
    if fixture:
        if source.count("falcon_keygen()") != 2:
            raise ValueError("Pinned demo's key generation has changed")
        source = source.replace("falcon_keygen()", "bench_fixture_keygen()")
    source = replace_once(source,
        'shake128 = hashlib.shake_128(bytes.fromhex("00"))\nTARGPP = shake128.digest(32)',
        "# Real salt/message targets are supplied by the benchmark driver.")
    source = replace_once(source,
        "f_t=poly_t.urandom_static(FALCON_RING,FALCON_RING.mod,TARGPP,0)",
        "f_t=bench_sample_target(j,FALCON_RING)")
    source = replace_once(source, "pk_list+=[l_pk]",
        "pk_list+=[l_pk]\n        pkenc_list.append(bytes(ffi.buffer(pkenc.ptr,897)))")
    marker = "stmnt=PS.output_statement()"
    if source.count(marker) != 1:
        raise ValueError("Pinned demo has changed its proof boundary")
    preparation_source = source.split(marker)[0]
    namespace = {
        "__name__": "__benchmark_input__",
        "bench_sample_target": sample_target,
        "bench_fixture_keygen": fixture_keygen,
        "pkenc_list": [],
    }
    exec(compile(preparation_source, str(script_path), "exec"), namespace)
    prover = namespace["PS"]
    public_keys = namespace["pkenc_list"]
    if len(public_keys) != args.signers or any(salt is None for salt in salts):
        raise RuntimeError("Incomplete public inputs")
    expected_salts = 1 if args.salt_mode == "common" else args.signers
    if len(set(public_keys)) != args.signers or len(set(salts)) != expected_salts:
        raise RuntimeError("Unexpected number of distinct keys or salts")
    if fixture and key_index != args.signers:
        raise RuntimeError("Fixture keys were not consumed exactly once")
    if prover.simple_verify(prover.statement, prover.witness) != 1:
        raise RuntimeError("Prover witness failed its sanity check")
    start = time.perf_counter()
    proof = prover.pack_prove()
    prove_seconds = time.perf_counter() - start
    if proof[0] != 0:
        raise RuntimeError(f"Parameter generation failed: {proof[0]}")

    class PublicStatement(labrados.proof_statement):
        """Use public shape metadata without allocating secret witness vectors."""
        def func_choose_define(self, primesize):
            super().func_choose_define(primesize)
            self.init_witness = lambda *unused: None
            self.free_witness = lambda *unused: None

    def rebuild(keys, targets):
        # All inputs here are public. Do not reuse any prover polynomials.
        n = len(keys)
        if len(targets) != n:
            raise ValueError("Public-input length mismatch")
        if args.demo == "agg_sig":
            vps = PublicStatement([512] * (3*n), [1] * (3*n),
                namespace["norms"] * n, n, namespace["PRIMESIZE"],
                approx_norm_list=[(3*j+2, namespace["lift_normsq_guarantee"])
                                  for j in range(n)])
            stride = 3
        else:
            vps = PublicStatement([512] * (4*n), [2, 2, 1, 1] * n,
                namespace["norms"] * n, n, namespace["PRIMESIZE"])
            stride = 4
        ring = namespace["BIGMOD_RING"]
        identity = lazer.int_to_poly(1, ring)
        for j, (encoded_key, target) in enumerate(zip(keys, targets)):
            key = lazer.falcon_pkenc()
            lazer.ffi.memmove(key.ptr, encoded_key, len(encoded_key))
            public_key = lazer.falcon_decode_pk(key).lift(ring)
            lifted_target = target_polynomial(target, namespace["FALCON_RING"]).lift(ring)
            if args.demo == "agg_sig":
                left = [public_key, identity, identity * 12289]
            else:
                sb, lb = namespace["SIG_BASE"], namespace["LIFT_BASE"]
                left = [
                    lazer.polyvec_t(ring, 2, [public_key * sb, identity * sb]),
                    lazer.polyvec_t(ring, 2, [public_key, identity]),
                    identity * 12289 * lb, identity * 12289,
                ]
            vps.append_statement(left, list(range(stride*j, stride*(j+1))), lifted_target)
        if vps.cur_witness_num != 0 or vps.cur_constraint_num != n:
            raise RuntimeError("Verifier statement is incomplete or contains witness values")
        return vps

    # Commitment-key cache is warm from proving, as in the upstream benchmark.
    # Key decoding and statement coefficients are rebuilt with no application cache.
    start = time.perf_counter()
    targets = verifier_targets(salts, message)
    after_hash = time.perf_counter()
    verifier = rebuild(public_keys, targets)
    after_statement = time.perf_counter()
    verified = verifier.verify(verifier.statement, proof[1], proof[2]) == 1
    after_verify = time.perf_counter()
    print("Pack Verify =", verified, flush=True)
    if not verified:
        raise RuntimeError("Proof rejected against independently rebuilt public statement")

    # Keep statements alive: their destructors clear a process-global key cache.
    controls = {}
    control_statements = []
    if args.controls:
        changed_message = bytes([message[0] ^ 1]) + message[1:]
        changed_salts = list(salts)
        changed_salts[0] = bytes([salts[0][0] ^ 1]) + salts[0][1:]
        if args.salt_mode == "common":
            try:
                verifier_targets(changed_salts, message)
            except ValueError:
                controls["mixed_salts_rejected"] = True
            else:
                raise RuntimeError("Common-salt mode accepted mixed salts")
            changed_salts = [changed_salts[0]] * args.signers
        changed_keys = list(public_keys)
        changed_keys[0], changed_keys[1] = changed_keys[1], changed_keys[0]
        for name, keys, test_salts, msg in [
            ("changed_message_rejected", public_keys, salts, changed_message),
            ("changed_salt_rejected", public_keys, changed_salts, message),
            ("changed_keys_rejected", changed_keys, salts, message),
        ]:
            test_targets = verifier_targets(test_salts, msg)
            statement = rebuild(keys, test_targets)
            control_statements.append(statement)
            print(f"CONTROL {name}: expecting verifier rejection", flush=True)
            controls[name] = statement.verify(statement.statement, proof[1], proof[2]) != 1
            if not controls[name]:
                raise RuntimeError(f"Negative control failed: {name}")

    result = {
        "ok": True, "demo": args.demo, "signers": args.signers, "trial": args.trial,
        "same_key": False, "shared_message": True, "message_bytes": len(message),
        "salt_mode": args.salt_mode, "distinct_salts": len(set(salts)),
        "salt_bytes_per_signer": 40, "salt_total_bytes": 40 * expected_salts,
        "hash_to_point_calls": expected_salts,
        "public_inputs_sha256": hashlib.sha256(message + b"".join(public_keys)).hexdigest(),
        "fixture_sha256": hashlib.sha256(args.fixture.read_bytes()).hexdigest() if args.fixture else None,
        "distinct_targets": len({bytes(t) for t in targets}),
        "sampling_rejections": namespace["REJ"], "controls": controls,
        "verifier_witness_vectors_supplied": verifier.cur_witness_num,
        "timings": {
            "keygen_seconds": namespace["keytime_end"] - namespace["keytime_start"],
            "signature_preparation_seconds": namespace["sig_end"] - namespace["sig_start"],
            "prove_seconds": prove_seconds,
            "hash_seconds": after_hash - start,
            "statement_seconds": after_statement - after_hash,
            "proof_verify_seconds": after_verify - after_statement,
            "verify_total_seconds": after_verify - start,
        },
        "sources": {
            "upstream_demo_sha256": source_sha256,
            "preparation_source_sha256": hashlib.sha256(preparation_source.encode()).hexdigest(),
            "helper_library_sha256": hashlib.sha256(helper_path.read_bytes()).hexdigest(),
            "driver_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
            "python_binding_sha256": hashlib.sha256(Path(_lazer_cffi.__file__).read_bytes()).hexdigest(),
        },
        "timing_notes": [
            "Hash timing includes ctypes calls and output-buffer allocation.",
            "Statement timing includes encoded-key decoding, lifting and all constraints.",
            "No cached public-key preparation; process-global commitment key is warm from proving.",
            "Total excludes proof/parameter decoding, signer lookup and network transport.",
            "Proving includes parameter generation; preparation is not standalone signing.",
            "Proof statement and norm choices are unchanged from the pinned upstream demo.",
            "Common-salt mode hashes once; the sampler remains randomized and does not implement production deterministic signing.",
            "With a fixture, keygen_seconds measures encoded-key loading and decoding; fixture generation is excluded.",
        ],
    }
    if result["distinct_targets"] != expected_salts:
        raise RuntimeError("Unexpected number of distinct hash targets")
    print("BENCHMARK_JSON " + json.dumps(result, sort_keys=True), flush=True)


if __name__ == "__main__":
    main()
