"""Block size versus propagation time from PoolTool arrival data.

Inputs are the files fetch.py writes (blocks.csv and tips.tsv), or the
Leios empty-block sample via --leios-tsv for a size-free baseline.

Per block we compute the quantiles of "milliseconds from slot start until
the reporting relay adopted the block" across all reporters, then group
blocks into body-size bins and fit per-block p50 and p95 against size.
Stdlib only.

Run:  python analyze.py --blocks out/blocks.csv --tips out/tips.tsv
      python analyze.py --leios-tsv data/leios-empty-blocks.tsv.gz
"""

import argparse
import csv
import gzip
import statistics
import sys
from collections import defaultdict

BINS = [(0, 4, "empty"), (5, 2000, "5 B-2 kB"), (2001, 5000, "2-5 kB"),
        (5001, 10000, "5-10 kB"), (10001, 20000, "10-20 kB"),
        (20001, 40000, "20-40 kB"), (40001, 65536, "40-64 kB"),
        (65537, 90112, "64-90 kB")]
QS = (0.5, 0.75, 0.9, 0.95, 0.99)


def quantile(sorted_vals, q):
    if not sorted_vals:
        return float("nan")
    i = min(len(sorted_vals) - 1, int(q * len(sorted_vals)))
    return sorted_vals[i]


def open_text(path):
    return gzip.open(path, "rt") if path.endswith(".gz") else open(path)


def load_fetch(blocks_path, tips_path, drop_negative):
    blocks = {}
    with open(blocks_path) as f:
        for r in csv.DictReader(f):
            blocks[r["hash"]] = {"size": int(r["block_size"]), "height": int(r["block_height"]),
                                 "tx_count": int(r["tx_count"]), "epoch": int(r["epoch_no"]),
                                 "pool": r.get("pool", ""), "ms": []}
    dropped = 0
    with open(tips_path) as f:
        for r in csv.DictReader(f, delimiter="\t"):
            ms = int(r["ms"])
            if drop_negative and ms < 0:
                dropped += 1
                continue
            if r["hash"] in blocks:
                blocks[r["hash"]]["ms"].append(ms)
    return [b for b in blocks.values() if b["ms"]], dropped


def load_leios(path, drop_negative):
    blocks, dropped = {}, 0
    with open_text(path) as f:
        rd = csv.reader(f, delimiter="\t")
        next(rd)
        for epoch, slot, ms in rd:
            ms = int(ms)
            if drop_negative and ms < 0:
                dropped += 1
                continue
            b = blocks.setdefault((int(epoch), int(slot)),
                                  {"size": 4, "height": 0, "tx_count": 0,
                                   "epoch": int(epoch), "pool": "", "ms": []})
            b["ms"].append(ms)
    return list(blocks.values()), dropped


def per_block(blocks):
    for b in blocks:
        s = sorted(b["ms"])
        b["n"] = len(s)
        for q in QS:
            b[f"p{int(q * 100)}"] = quantile(s, q)
        b["within1s"] = sum(1 for x in s if x <= 1000) / len(s)
        b["within3s"] = sum(1 for x in s if x <= 3000) / len(s)
        b["within5s"] = sum(1 for x in s if x <= 5000) / len(s)


def ols(xs, ys):
    n = len(xs)
    if n < 3:
        return None
    mx, my = statistics.fmean(xs), statistics.fmean(ys)
    sxx = sum((x - mx) ** 2 for x in xs)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    if sxx == 0:
        return None
    slope = sxy / sxx
    icpt = my - slope * mx
    ss_res = sum((y - icpt - slope * x) ** 2 for x, y in zip(xs, ys))
    ss_tot = sum((y - my) ** 2 for y in ys)
    r2 = 1 - ss_res / ss_tot if ss_tot else float("nan")
    se = (ss_res / (n - 2) / sxx) ** 0.5 if n > 2 else float("nan")
    return slope, icpt, r2, se


def rank(vals):
    order = sorted(range(len(vals)), key=lambda i: vals[i])
    r = [0.0] * len(vals)
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and vals[order[j + 1]] == vals[order[i]]:
            j += 1
        for k in range(i, j + 1):
            r[order[k]] = (i + j) / 2 + 1
        i = j + 1
    return r


def spearman(xs, ys):
    rx, ry = rank(xs), rank(ys)
    mx, my = statistics.fmean(rx), statistics.fmean(ry)
    num = sum((a - mx) * (b - my) for a, b in zip(rx, ry))
    den = (sum((a - mx) ** 2 for a in rx) * sum((b - my) ** 2 for b in ry)) ** 0.5
    return num / den if den else float("nan")


def write_per_block(blocks, path):
    with open(path, "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["block_height", "epoch", "pool", "body_size", "tx_count", "reporters",
                    "p50", "p75", "p90", "p95", "p99", "within1s", "within3s", "within5s"])
        for b in sorted(blocks, key=lambda b: b["height"]):
            w.writerow([b["height"], b["epoch"], b["pool"], b["size"], b["tx_count"], b["n"],
                        b["p50"], b["p75"], b["p90"], b["p95"], b["p99"],
                        f"{b['within1s']:.4f}", f"{b['within3s']:.4f}", f"{b['within5s']:.4f}"])


def report(blocks, dropped, label, min_reporters=20, per_block_out=None):
    thin = [b for b in blocks if len(b["ms"]) < min_reporters]
    blocks = [b for b in blocks if len(b["ms"]) >= min_reporters]
    per_block(blocks)
    if per_block_out:
        write_per_block(blocks, per_block_out)
    n_rep = sum(b["n"] for b in blocks)
    print(f"## {label}\n")
    print(f"{len(blocks)} blocks, {n_rep} reporter records, "
          f"{dropped} negative (clock-skew) records dropped, "
          f"{len(thin)} blocks with fewer than {min_reporters} reporters dropped, "
          f"reporters per block median {int(statistics.median(b['n'] for b in blocks))}.\n")

    pooled = sorted(x for b in blocks for x in b["ms"])
    print("Pooled quantiles over all reporter records (ms from slot start):\n")
    print("| " + " | ".join(f"p{int(q * 100)}" for q in QS) + " | within 1 s | within 3 s | within 5 s |")
    print("|" + "---|" * (len(QS) + 3))
    print("| " + " | ".join(f"{quantile(pooled, q):,}" for q in QS)
          + f" | {100 * sum(1 for x in pooled if x <= 1000) / len(pooled):.1f}%"
          + f" | {100 * sum(1 for x in pooled if x <= 3000) / len(pooled):.1f}%"
          + f" | {100 * sum(1 for x in pooled if x <= 5000) / len(pooled):.1f}% |\n")

    print("Spread of per-block statistics (each block's own quantile, then the "
          "distribution of that across blocks):\n")
    print("| per-block stat | min | p10 | median | p90 | max |")
    print("|---|---|---|---|---|---|")
    for key in ("p50", "p95", "within1s"):
        vals = sorted(b[key] for b in blocks)
        fmt = (lambda v: f"{100 * v:.1f}%") if key.startswith("within") else (lambda v: f"{v:,}")
        print(f"| {key} | {fmt(vals[0])} | {fmt(quantile(vals, .1))} | {fmt(quantile(vals, .5))} "
              f"| {fmt(quantile(vals, .9))} | {fmt(vals[-1])} |")
    print()

    by_bin = defaultdict(list)
    for b in blocks:
        for lo, hi, name in BINS:
            if lo <= b["size"] <= hi:
                by_bin[name].append(b)
                break
    if len(by_bin) > 1:
        print("By body-size bin. 'pooled' quantiles use every reporter record in the "
              "bin; 'median of per-block' takes each block's quantile first, which "
              "weights blocks equally.\n")
        print("| bin | blocks | mean size | pooled p50 | pooled p95 | median of per-block p50 "
              "| median of per-block p95 | mean within 1 s |")
        print("|---|---|---|---|---|---|---|---|")
        for lo, hi, name in BINS:
            bs = by_bin.get(name)
            if not bs:
                continue
            pl = sorted(x for b in bs for x in b["ms"])
            print(f"| {name} | {len(bs)} | {statistics.fmean(b['size'] for b in bs):,.0f} B "
                  f"| {quantile(pl, .5):,} | {quantile(pl, .95):,} "
                  f"| {statistics.median(b['p50'] for b in bs):,.0f} "
                  f"| {statistics.median(b['p95'] for b in bs):,.0f} "
                  f"| {100 * statistics.fmean(b['within1s'] for b in bs):.1f}% |")
        print()

    sizes = [b["size"] for b in blocks]
    if len(set(sizes)) > 2:
        print("Fits of per-block statistic against body size (kB):\n")
        print("| stat | slope ms/kB | ± s.e. | intercept ms | r² | Spearman ρ |")
        print("|---|---|---|---|---|---|")
        xs = [s / 1000 for s in sizes]
        for key in ("p50", "p95"):
            ys = [b[key] for b in blocks]
            fit = ols(xs, ys)
            if fit:
                slope, icpt, r2, se = fit
                print(f"| {key} | {slope:.1f} | {se:.1f} | {icpt:,.0f} | {r2:.3f} | {spearman(xs, ys):.3f} |")
        print()
        by_epoch = defaultdict(list)
        for b in blocks:
            by_epoch[b["epoch"]].append(b)
        print("Per-epoch spread, to see whether size effects survive within one epoch:\n")
        print("| epoch | blocks | empty-block median p95 | non-empty median p95 | p95 slope ms/kB |")
        print("|---|---|---|---|---|")
        for e in sorted(by_epoch):
            bs = by_epoch[e]
            empt = [b["p95"] for b in bs if b["size"] <= 4]
            full = [b["p95"] for b in bs if b["size"] > 4]
            fit = ols([b["size"] / 1000 for b in bs], [b["p95"] for b in bs])
            print(f"| {e} | {len(bs)} | {statistics.median(empt) if empt else float('nan'):,.0f} "
                  f"| {statistics.median(full) if full else float('nan'):,.0f} "
                  f"| {fit[0] if fit else float('nan'):.1f} |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--blocks", help="blocks.csv from fetch.py")
    ap.add_argument("--tips", help="tips.tsv from fetch.py")
    ap.add_argument("--leios-tsv", help="Leios delta-header timings.tsv(.gz), empty blocks only")
    ap.add_argument("--min-reporters", type=int, default=20,
                    help="drop blocks with fewer reporters than this (default 20)")
    ap.add_argument("--per-block-out", help="write one row per block with its quantiles to this CSV")
    ap.add_argument("--keep-negative", action="store_true",
                    help="keep negative arrival times (reporter clock ahead of slot time)")
    args = ap.parse_args()
    if args.leios_tsv:
        blocks, dropped = load_leios(args.leios_tsv, not args.keep_negative)
        report(blocks, dropped, "Leios empty-block sample (one median empty block per epoch)", args.min_reporters)
    if args.blocks and args.tips:
        blocks, dropped = load_fetch(args.blocks, args.tips, not args.keep_negative)
        report(blocks, dropped, f"PoolTool sample from {args.blocks}", args.min_reporters, args.per_block_out)
    if not (args.leios_tsv or (args.blocks and args.tips)):
        ap.error("give --leios-tsv or both --blocks and --tips")


if __name__ == "__main__":
    main()
