"""Per-transaction anatomy and per-epoch witness statistics from raw CBOR.

Third stage of the witness measurement. Reads data/survey/tx_cbor/epoch_*.jsonl
written by fetch_tx_cbor.py, splits every transaction with cbor.py and writes:

  data/survey/txs.csv    one row per transaction (not committed): era,
                         size, body/witness-set/aux bytes, counts of
                         inputs, outputs, collateral and reference inputs,
                         required signers, certificates, withdrawals, and
                         count plus bytes of each witness-set component:
                         vkey, bootstrap, native scripts, Plutus scripts
                         (v1+v2+v3), datums, redeemers
  out/survey/anatomy/    per-epoch witness statistics and headline numbers

Byte counts are spans of the original bytes, so a component's bytes
include its own CBOR framing but not its map key (one byte).

Signatures checked inside Plutus scripts sit in redeemer or datum
arguments as plain byte strings and cannot be identified for certain.
The est_* columns hold only a data-shape diagnostic, not a bound:
byte strings of exactly 64 B inside redeemers and datums
(witness datums and inline output datums), matching Ed25519, ECDSA and
Schnorr secp256k1 signature lengths, and
the subset that sit next to a 32 or 33 B string, the matching key size,
in the same constructor or list. Strings that are entirely printable
ASCII are excluded: a 32 B hash written as 64 hex characters is common in
datums and a real signature is never text. Other binary 64 B values (two
concatenated hashes, say) still count. Packed or reconstructed signatures,
other signature schemes and referenced input data may be missed. Keep this
apart from measured witness counts. Confirming would need the scripts
themselves (flat-decoded UPLC checked for the verify* builtins).

Check: for each block, the transaction sizes summed against the body size
Koios listed for it. The body regroups the same bytes (bodies, witness
sets, aux data, invalid indices) so the two differ by a few bytes per
transaction; a larger gap means the CBOR is not the on-chain bytes.

Run from the chain-growth folder:
      python transaction-witnesses/witness_anatomy.py
      python transaction-witnesses/witness_anatomy.py --self-test
"""

import argparse
import csv
import glob
import json
import os
import statistics
import shutil
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import sys
from collections import defaultdict

import cbor

ERAS = [(208, "shelley"), (236, "allegra"), (251, "mary"), (290, "alonzo"), (365, "babbage"), (507, "conway")]
WITNESS_KEYS = {0: "vkey", 1: "native", 2: "bootstrap", 3: "plutus_v1", 4: "datum",
                5: "redeemer", 6: "plutus_v2", 7: "plutus_v3"}
BODY_COUNTS = {0: "inputs", 1: "outputs", 4: "certs", 5: "withdrawals", 13: "collateral_inputs",
               14: "required_signers", 18: "reference_inputs"}
TX_FIELDS = ["tx_hash", "block_hash", "block_height", "epoch", "era", "size", "body_bytes",
             "witness_set_bytes", "aux_bytes", "is_valid",
             "inputs", "outputs", "collateral_inputs", "reference_inputs", "required_signers",
             "certs", "withdrawals",
             "vkey_n", "vkey_bytes", "bootstrap_n", "bootstrap_bytes", "native_n", "native_bytes",
             "plutus_n", "plutus_bytes", "datum_n", "datum_bytes", "redeemer_n", "redeemer_bytes",
             # estimate, see docstring: signature-shaped byte strings in script data
             "est_sig64_redeemer", "est_sig64_redeemer_paired", "est_sig64_datum", "est_sig64_datum_paired"]
SIG_LEN = 64
KEY_LENS = (32, 33)


def era_of(epoch):
    era = "byron"
    for start, name in ERAS:
        if epoch >= start:
            era = name
    return era


def looks_like_sig(value):
    """Exactly SIG_LEN bytes and not printable text (hex-encoded hashes are text)."""
    return len(value) == SIG_LEN and not all(32 <= b < 127 for b in value)


def sig_shaped(item):
    """(n64, n64_paired) over a Plutus Data tree: binary byte strings of exactly SIG_LEN bytes,
    and those with a KEY_LENS-byte sibling in the same array (constructor fields or list)."""
    n = paired = 0
    stack = [item]
    while stack:
        it = cbor.untag(stack.pop())
        if it is None:
            continue
        if it.kind == "bytes":
            if looks_like_sig(it.value):
                n += 1
        elif it.kind == "array":
            kids = [cbor.untag(k) for k in it.value]
            has_key = any(k.kind == "bytes" and len(k.value) in KEY_LENS for k in kids)
            for k in kids:
                if k.kind == "bytes":
                    if looks_like_sig(k.value):
                        n += 1
                        paired += has_key
                else:
                    stack.append(k)
        elif it.kind == "map":
            for k, v in it.value:
                stack.extend((k, v))
    return n, paired


def redeemer_data(redeemers):
    """Data items of a redeemer set: Babbage array of [tag, index, data, ex_units]
    or Conway map {[tag, index]: [data, ex_units]}."""
    r = cbor.untag(redeemers)
    if r is None:
        return []
    if r.kind == "array":
        return [cbor.untag(x).value[2] for x in r.value if cbor.count(x) >= 3]
    if r.kind == "map":
        return [cbor.untag(v).value[0] for _, v in r.value if cbor.count(v) >= 1]
    return []


def inline_datums(outputs):
    """Decoded inline datums of Babbage-style outputs: map key 2 holding [1, #6.24(bytes)]."""
    out = []
    for o in (cbor.untag(outputs).value if outputs is not None else []):
        d = cbor.map_get(o, 2) if cbor.untag(o).kind == "map" else None
        if d is None or cbor.count(d) != 2:
            continue
        kind, payload = cbor.untag(d).value
        payload = cbor.untag(payload)
        if kind.value == 1 and payload.kind == "bytes":
            try:
                out.append(cbor.decode(payload.value))
            except cbor.CborError:
                pass
    return out


def anatomy(buf, epoch):
    """Split one transaction's bytes into the TX_FIELDS measurements (minus identifiers)."""
    tx = cbor.decode(buf)
    if tx.kind != "array" or len(tx.value) not in (3, 4):
        raise cbor.CborError(f"transaction is {tx.kind} of {len(tx.value) if tx.kind == 'array' else '-'}")
    if len(tx.value) == 4:
        body, wits, valid, aux = tx.value
        is_valid = 1 if valid.kind == "simple" and valid.value == 21 else 0
    else:
        body, wits, aux = tx.value
        is_valid = 1
    rec = {"epoch": epoch, "era": era_of(epoch), "size": len(buf), "body_bytes": body.size,
           "witness_set_bytes": wits.size, "aux_bytes": 0 if cbor.is_null(aux) else aux.size,
           "is_valid": is_valid}
    for key, name in BODY_COUNTS.items():
        rec[name] = cbor.count(cbor.map_get(body, key))
    parts = defaultdict(int)
    for key, name in WITNESS_KEYS.items():
        v = cbor.map_get(wits, key)
        if v is None:
            continue
        group = "plutus" if name.startswith("plutus") else name
        parts[group + "_n"] += cbor.count(v)
        parts[group + "_bytes"] += v.size
    for group in ("vkey", "bootstrap", "native", "plutus", "datum", "redeemer"):
        rec[group + "_n"] = parts[group + "_n"]
        rec[group + "_bytes"] = parts[group + "_bytes"]
    # estimate: signature-shaped byte strings in redeemers and datums
    r64 = [sig_shaped(d) for d in redeemer_data(cbor.map_get(wits, 5))]
    datums = list((cbor.untag(cbor.map_get(wits, 4)) or cbor.Item("array", [], 0, 0)).value)
    datums += inline_datums(cbor.map_get(body, 1))
    d64 = [sig_shaped(d) for d in datums]
    rec["est_sig64_redeemer"] = sum(n for n, _ in r64)
    rec["est_sig64_redeemer_paired"] = sum(p for _, p in r64)
    rec["est_sig64_datum"] = sum(n for n, _ in d64)
    rec["est_sig64_datum_paired"] = sum(p for _, p in d64)
    return rec


def parse_epoch(job):
    """Parse one atomic input epoch; malformed CBOR aborts the run."""
    path, output = job
    n = 0
    with open(path) as src, open(output, "w", newline="") as dst:
        writer = csv.DictWriter(dst, fieldnames=TX_FIELDS)
        for line in src:
            r = json.loads(line)
            try:
                rec = anatomy(bytes.fromhex(r["cbor"]), int(r["epoch_no"]))
            except (cbor.CborError, ValueError) as exc:
                raise ValueError(f"cannot parse {r['tx_hash']}: {exc}") from exc
            rec.update(tx_hash=r["tx_hash"], block_hash=r["block_hash"], block_height=r["block_height"])
            writer.writerow(rec)
            n += 1
    return path, output, n


def parse_all(cbor_dir, txs_path, workers=4):
    Path(txs_path).parent.mkdir(parents=True, exist_ok=True)
    paths = sorted(glob.glob(os.path.join(cbor_dir, "epoch_*.jsonl")),
                   key=lambda p: int(os.path.basename(p)[6:-6]))
    if not paths or workers < 1:
        raise ValueError("raw epoch files and a positive worker count are required")
    tmp_path = str(txs_path) + ".tmp"
    n = 0
    with tempfile.TemporaryDirectory(prefix="chain-growth-parse-") as temp:
        jobs = [(path, os.path.join(temp, f"{i}.csv")) for i, path in enumerate(paths)]
        with ProcessPoolExecutor(workers) as pool, open(tmp_path, "w", newline="") as f:
            csv.DictWriter(f, fieldnames=TX_FIELDS).writeheader()
            for path, output, count in pool.map(parse_epoch, jobs):
                with open(output, newline="") as shard:
                    shutil.copyfileobj(shard, f)
                os.remove(output)
                n += count
                print(f"  {os.path.basename(path)}: parsed, {n:,} transactions so far", flush=True)
    os.replace(tmp_path, txs_path)
    print(f"{n:,} transactions parsed, 0 unparseable", flush=True)
    return n, 0


def q(values, p):
    if not values:
        return 0
    s = sorted(values)
    return s[min(len(s) - 1, int(round(p * (len(s) - 1))))]


def share(part, whole):
    return part / whole if whole else 0.0


def aggregate(txs_path):
    """Per-epoch dict of statistics from txs.csv."""
    by_epoch = defaultdict(list)
    with open(txs_path, newline="") as f:
        for r in csv.DictReader(f):
            by_epoch[int(r["epoch"])].append({k: (int(v) if k not in ("tx_hash", "block_hash", "era") else v)
                                              for k, v in r.items()})
    out = []
    for e in sorted(by_epoch):
        rows = by_epoch[e]
        total = sum(r["size"] for r in rows)
        sizes = [r["size"] for r in rows]
        vk = [r["vkey_n"] for r in rows]
        vkey_bytes = sum(r["vkey_bytes"] for r in rows)
        vkey_n = sum(vk)
        script_txs = sum(1 for r in rows if r["native_n"] or r["plutus_n"] or r["redeemer_n"])
        out.append({
            "epoch": e, "era": rows[0]["era"], "blocks": len({r["block_hash"] for r in rows}),
            "txs": len(rows), "tx_bytes": total,
            "size_mean": round(total / len(rows)), "size_median": q(sizes, 0.5),
            "size_p90": q(sizes, 0.9), "size_p99": q(sizes, 0.99), "size_max": max(sizes),
            "witness_set_share": round(share(sum(r["witness_set_bytes"] for r in rows), total), 4),
            "vkey_share": round(share(vkey_bytes, total), 4),
            "bootstrap_share": round(share(sum(r["bootstrap_bytes"] for r in rows), total), 4),
            "native_share": round(share(sum(r["native_bytes"] for r in rows), total), 4),
            "plutus_share": round(share(sum(r["plutus_bytes"] for r in rows), total), 4),
            "datum_share": round(share(sum(r["datum_bytes"] for r in rows), total), 4),
            "redeemer_share": round(share(sum(r["redeemer_bytes"] for r in rows), total), 4),
            "aux_share": round(share(sum(r["aux_bytes"] for r in rows), total), 4),
            "vkey_per_tx": round(vkey_n / len(rows), 3),
            "vkey_p50": q(vk, 0.5), "vkey_p90": q(vk, 0.9), "vkey_p99": q(vk, 0.99), "vkey_max": max(vk),
            "bytes_per_vkey": round(vkey_bytes / vkey_n, 1) if vkey_n else 0,
            "bootstrap_per_tx": round(sum(r["bootstrap_n"] for r in rows) / len(rows), 4),
            "required_signers_per_tx": round(sum(r["required_signers"] for r in rows) / len(rows), 3),
            "script_tx_share": round(script_txs / len(rows), 4),
            "invalid_txs": sum(1 for r in rows if not r["is_valid"]),
            # estimate columns, see docstring
            "est_sig64_redeemer_per_tx": round(sum(r["est_sig64_redeemer"] for r in rows) / len(rows), 4),
            "est_sig64_redeemer_paired_per_tx": round(sum(r["est_sig64_redeemer_paired"] for r in rows) / len(rows), 4),
            "est_txs_with_sig64_redeemer": round(sum(1 for r in rows if r["est_sig64_redeemer"]) / len(rows), 4),
            "est_sig64_datum_per_tx": round(sum(r["est_sig64_datum"] for r in rows) / len(rows), 4),
            "est_sig64_datum_paired_per_tx": round(sum(r["est_sig64_datum_paired"] for r in rows) / len(rows), 4),
            "est_txs_with_sig64_datum": round(sum(1 for r in rows if r["est_sig64_datum"]) / len(rows), 4),
        })
    return out


def block_check(txs_path, frame_path):
    """Compare summed transaction bytes per block with the listed body size."""
    listed = {}
    with open(frame_path, newline="") as f:
        for r in csv.DictReader(f):
            if r["hash"] in listed:
                raise ValueError("duplicate block in frame")
            listed[r["hash"]] = (int(r["block_size"]), int(r["tx_count"]))
    summed, counts = defaultdict(int), defaultdict(int)
    seen = set()
    with open(txs_path, newline="") as f:
        for r in csv.DictReader(f):
            if r["tx_hash"] in seen or r["block_hash"] not in listed:
                raise ValueError("duplicate transaction or unexpected block")
            seen.add(r["tx_hash"])
            summed[r["block_hash"]] += int(r["size"])
            counts[r["block_hash"]] += 1
    n = incomplete = off = 0
    diffs = []
    for h, (body, tx_count) in listed.items():
        total = summed[h]
        n += 1
        if counts[h] != tx_count:
            incomplete += 1
            continue
        diffs.append(body - total)
        if abs(body - total) > 16 + 4 * tx_count:
            off += 1
    return {"blocks": n, "incomplete": incomplete, "off": off,
            "diff_median": statistics.median(diffs) if diffs else 0,
            "diff_min": min(diffs) if diffs else 0, "diff_max": max(diffs) if diffs else 0}


def summary(epochs, check, dense_from):
    def pooled(rows):
        txs = sum(r["txs"] for r in rows)
        total = sum(r["tx_bytes"] for r in rows)
        vk = sum(r["vkey_per_tx"] * r["txs"] for r in rows)
        return {
            "epochs": f"{rows[0]['epoch']}..{rows[-1]['epoch']}", "blocks": sum(r["blocks"] for r in rows),
            "txs": txs, "mean tx B": round(total / txs) if txs else 0,
            "witness set": share(sum(r["witness_set_share"] * r["tx_bytes"] for r in rows), total),
            "vkey": share(sum(r["vkey_share"] * r["tx_bytes"] for r in rows), total),
            "bootstrap": share(sum(r["bootstrap_share"] * r["tx_bytes"] for r in rows), total),
            "scripts+datums+redeemers": share(sum((r["native_share"] + r["plutus_share"] + r["datum_share"]
                                                   + r["redeemer_share"]) * r["tx_bytes"] for r in rows), total),
            "vkey/tx": vk / txs if txs else 0,
            "script txs": share(sum(r["script_tx_share"] * r["txs"] for r in rows), txs),
        }

    def fmt(d):
        return (f"| {d['epochs']} | {d['blocks']:,} | {d['txs']:,} | {d['mean tx B']:,} | {d['witness set']:.1%} | "
                f"{d['vkey']:.1%} | {d['bootstrap']:.1%} | {d['scripts+datums+redeemers']:.1%} | "
                f"{d['vkey/tx']:.2f} | {d['script txs']:.1%} |")

    lines = ["# Witness anatomy of sampled mainnet transactions\n",
             "Unweighted sample diagnostics only. Use survey.py for population estimates and confidence intervals.\n",
             "| epochs | blocks | txs | mean tx B | witness set | vkey | bootstrap | scripts+datums+redeemers | vkey/tx | script txs |",
             "|---|---|---|---|---|---|---|---|---|---|"]
    lines.append(fmt(pooled(epochs)))
    recent = [r for r in epochs if r["epoch"] >= dense_from]
    if recent:
        lines.append(fmt(pooled(recent)))
    by_era = defaultdict(list)
    for r in epochs:
        by_era[r["era"]].append(r)
    lines.append("\nBy era:\n")
    lines.append("| era | epochs | blocks | txs | mean tx B | witness set | vkey | bootstrap | scripts+datums+redeemers | vkey/tx | script txs |")
    lines.append("|---|---|---|---|---|---|---|---|---|---|---|")
    for _, name in ERAS:
        if name in by_era:
            lines.append(f"| {name} " + fmt(pooled(by_era[name])))
    lines.append("\n## Estimate, kept apart: signature-shaped data inside scripts\n")
    lines.append("Diagnostic count of binary byte strings of exactly 64 B in redeemers and datums; 64-character text (hex-written hashes) is excluded. 'paired' means a 32 or 33 B "
                 "string (a key) sits beside it. Not a measurement: other binary 64 B values count too, and "
                 "other encodings may be missed, and nothing here confirms the script verifies them. Per 1,000 transactions, against the measured "
                 "vkey witnesses in the same transactions for scale.\n")
    lines.append("| epochs | txs | measured vkey witnesses | est. 64 B in redeemers | of which paired | txs with any | "
                 "est. 64 B in datums | of which paired | txs with any |")
    lines.append("|---|---|---|---|---|---|---|---|---|")

    def est(rows, label):
        txs = sum(r["txs"] for r in rows)
        k = 1000 / txs if txs else 0
        return (f"| {label} | {txs:,} | {sum(r['vkey_per_tx'] * r['txs'] for r in rows) * k:,.0f} | "
                f"{sum(r['est_sig64_redeemer_per_tx'] * r['txs'] for r in rows) * k:,.1f} | "
                f"{sum(r['est_sig64_redeemer_paired_per_tx'] * r['txs'] for r in rows) * k:,.1f} | "
                f"{sum(r['est_txs_with_sig64_redeemer'] * r['txs'] for r in rows) * k:,.1f} | "
                f"{sum(r['est_sig64_datum_per_tx'] * r['txs'] for r in rows) * k:,.1f} | "
                f"{sum(r['est_sig64_datum_paired_per_tx'] * r['txs'] for r in rows) * k:,.1f} | "
                f"{sum(r['est_txs_with_sig64_datum'] * r['txs'] for r in rows) * k:,.1f} |")

    lines.append(est(epochs, f"{epochs[0]['epoch']}..{epochs[-1]['epoch']}"))
    if recent:
        lines.append(est(recent, f"{recent[0]['epoch']}..{recent[-1]['epoch']}"))
    for _, name in ERAS:
        if name in by_era:
            lines.append(est(by_era[name], name))
    lines.append(f"\nBlock check: {check['blocks']:,} blocks with all listed transactions returned "
                 f"({check['incomplete']} incomplete, skipped); body size minus summed transaction bytes: "
                 f"median {check['diff_median']:.0f} B, range {check['diff_min']} to {check['diff_max']} B; "
                 f"{check['off']} blocks outside the 16 B + 4 B per transaction tolerance.\n")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cbor-dir", default="data/survey/tx_cbor")
    ap.add_argument("--frame", default="data/survey/sample_blocks.csv")
    ap.add_argument("--txs", default="data/survey/txs.csv")
    ap.add_argument("--out", default="out/survey/anatomy")
    ap.add_argument("--dense-from", type=int, default=634)
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--skip-parse", action="store_true", help="reuse an existing --txs file")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test()
        return
    if not args.skip_parse:
        parse_all(args.cbor_dir, args.txs, args.workers)
    epochs = aggregate(args.txs)
    os.makedirs(args.out, exist_ok=True)
    with open(os.path.join(args.out, "witness_epochs.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(epochs[0].keys()))
        w.writeheader()
        w.writerows(epochs)
    check = block_check(args.txs, args.frame) if os.path.exists(args.frame) else \
        {"blocks": 0, "incomplete": 0, "off": 0, "diff_median": 0, "diff_min": 0, "diff_max": 0}
    if check["incomplete"] or check["off"]:
        raise ValueError(f"block validation failed: {check}")
    text = summary(epochs, check, args.dense_from)
    with open(os.path.join(args.out, "witness_summary.md"), "w") as f:
        f.write(text)
    print(text)


def self_test():
    from cbor import enc
    vk, sig, h32 = b"\x01" * 32, b"\x02" * 64, b"\x03" * 32
    # Conway-shaped transaction: tag-258 sets, two vkey witnesses, a redeemer map, null aux
    body = {0: (258, [[h32, 0], [h32, 1]]), 1: [[b"\x00" * 29, 5_000_000]], 2: 200_000,
            13: (258, [[h32, 2]]), 14: (258, [b"\x04" * 28]), 18: (258, [[h32, 3]])}
    wits = {0: (258, [[vk, sig], [vk, sig]]), 5: {(0, 0): None}, 7: (258, [b"\x05" * 100])}
    # cbor.enc cannot key a map by a list, so build the redeemer map by hand
    redeemers = b"\xa1" + enc([0, 0]) + enc([b"\x06" * 10, [1000, 2000]])
    wits_enc = b"\xa3" + enc(0) + enc(wits[0]) + enc(5) + redeemers + enc(7) + enc(wits[7])
    tx = b"\x84" + enc(body) + wits_enc + b"\xf5" + b"\xf6"
    rec = anatomy(tx, 600)
    assert rec["era"] == "conway" and rec["size"] == len(tx) and rec["is_valid"] == 1
    assert rec["inputs"] == 2 and rec["outputs"] == 1 and rec["collateral_inputs"] == 1
    assert rec["required_signers"] == 1 and rec["reference_inputs"] == 1
    assert rec["vkey_n"] == 2 and rec["vkey_bytes"] == len(enc(wits[0])), rec
    assert rec["redeemer_n"] == 1 and rec["redeemer_bytes"] == len(redeemers)
    assert rec["plutus_n"] == 1 and rec["plutus_bytes"] == len(enc(wits[7]))
    assert rec["witness_set_bytes"] == len(wits_enc) and rec["aux_bytes"] == 0
    assert rec["body_bytes"] == len(enc(body))
    assert rec["est_sig64_redeemer"] == 0 and rec["est_sig64_datum"] == 0
    # signature-shaped data: redeemer constr [key32, sig64, msg], a witness datum with a lone sig64,
    # and an inline output datum (tag 24) holding [sig64, sig64] with no key
    sig64, key32 = b"\x09" * 64, b"\x0a" * 32
    red_data = enc((121, [key32, sig64, b"hello"]))
    redeemers2 = b"\xa1" + enc([0, 0]) + b"\x82" + red_data + enc([1000, 2000])
    inline = enc({0: b"\x00" * 29, 1: 5, 2: [1, (24, enc([sig64, sig64]))]})
    body3 = b"\xa3" + enc(0) + enc((258, [[h32, 0]])) + enc(1) + b"\x81" + inline + enc(2) + enc(1)
    wits3 = b"\xa2" + enc(4) + enc([(121, [sig64]), 7]) + enc(5) + redeemers2
    rec4 = anatomy(b"\x84" + body3 + wits3 + b"\xf5" + b"\xf6", 600)
    assert rec4["est_sig64_redeemer"] == 1 and rec4["est_sig64_redeemer_paired"] == 1, rec4
    assert rec4["est_sig64_datum"] == 3 and rec4["est_sig64_datum_paired"] == 0, rec4
    assert rec4["datum_n"] == 2 and rec4["redeemer_n"] == 1 and rec4["outputs"] == 1
    # Babbage array redeemers, 128 B blob (chunked) must not count
    red_b = enc([[0, 0, (121, [b"\x5f" + enc(b"\x0b" * 64)[1:] + enc(b"\x0b" * 64) + b"\xff"]), [1, 2]]])
    wits_b = b"\xa1" + enc(5) + red_b
    rec5 = anatomy(b"\x84" + body3 + wits_b + b"\xf5" + b"\xf6", 400)
    assert rec5["est_sig64_redeemer"] == 0 and rec5["est_sig64_datum"] == 2, rec5
    # a 32 B hash written as 64 hex characters is text and must not count
    hex_text = b"ab" * 32
    wits_h = b"\xa1" + enc(4) + enc([(121, [hex_text, key32])])
    rec6 = anatomy(b"\x84" + body3 + wits_h + b"\xf5" + b"\xf6", 600)
    assert rec6["est_sig64_datum"] == 2 and rec6["est_sig64_datum_paired"] == 0, rec6  # only the inline pair
    assert looks_like_sig(sig64) and not looks_like_sig(hex_text) and not looks_like_sig(sig64[:63])
    # Shelley-shaped: three elements, indefinite input array, bootstrap witness, metadata
    body2 = b"\xa3" + enc(0) + b"\x9f" + enc([h32, 0]) + b"\xff" + enc(1) + enc([[b"\x00" * 57, 1]]) + enc(2) + enc(1)
    wits2 = enc({2: [[vk, sig, b"\x07" * 32, b"\x08" * 10]]})
    aux2 = enc({674: {"msg": ["hello"]}})
    tx2 = b"\x83" + body2 + wits2 + aux2
    rec2 = anatomy(tx2, 210)
    assert rec2["era"] == "shelley" and rec2["inputs"] == 1 and rec2["is_valid"] == 1
    assert rec2["bootstrap_n"] == 1 and rec2["bootstrap_bytes"] == len(enc([[vk, sig, b"\x07" * 32, b"\x08" * 10]]))
    assert rec2["vkey_n"] == 0 and rec2["aux_bytes"] == len(aux2) and rec2["redeemer_n"] == 0
    # phase-2 invalid
    rec3 = anatomy(b"\x84" + enc(body) + wits_enc + b"\xf4" + b"\xf6", 400)
    assert rec3["is_valid"] == 0 and rec3["era"] == "babbage"
    try:
        anatomy(enc([1, 2]), 300)
    except cbor.CborError:
        pass
    else:
        raise AssertionError("accepted a 2-element array")
    assert q([1, 2, 3, 4, 5], 0.5) == 3 and q([], 0.9) == 0
    print("self-test ok")


if __name__ == "__main__":
    main()
