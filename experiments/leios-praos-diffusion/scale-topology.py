#!/usr/bin/env python3
"""Expand a v2/v3 graph, retaining producer/relay groups and link delays."""

import argparse
import copy
import json
import random
from pathlib import Path


def scale(nodes, count, seed):
    rng = random.Random(seed)
    producers = sorted(k for k, v in nodes.items() if v["stake"] > 0)
    groups = [[p, *nodes[p]["producers"]] for p in producers]
    grouped = [n for g in groups for n in g]
    if any(len(g) != 3 for g in groups) or len(set(grouped)) != len(grouped):
        raise ValueError("Expected disjoint producer groups with two relays each")
    others = sorted(set(nodes) - set(grouped))
    copies, extra = divmod(count, len(nodes))
    if copies < 1:
        raise ValueError("Target must be at least the source node count")
    # Add complete producer groups; use standalone relays for the remainder.
    choices = [n for n in range(len(groups) + 1) if 0 <= extra - 3*n <= len(others)]
    if not choices:
        raise ValueError("Cannot reach target while keeping producer groups intact")
    extra_groups = min(choices, key=lambda n: abs(n - extra*len(groups)/len(nodes)))
    extras = {n for g in rng.sample(groups, extra_groups) for n in g}
    extras.update(rng.sample(others, extra - 3*extra_groups))
    replicas = {n: [f"{n}-copy-{i}" for i in range(copies + (n in extras))]
                for n in sorted(nodes)}
    result = {}
    for n, names in replicas.items():
        for name in names:
            result[name] = copy.deepcopy(nodes[n])
            result[name]["producers"] = {}

    pairs = sorted({tuple(sorted((a, b))) for a, v in nodes.items()
                    for b in v["producers"]})
    for a, b in pairs:
        left, right = replicas[a][:], replicas[b][:]
        if a not in producers and b not in producers:
            # Randomly match replicas across groups. Use the same matching in
            # both directions when the original link was bidirectional.
            rng.shuffle(left)
            rng.shuffle(right)
        elif len(left) != len(right):
            raise ValueError("Producer and attached relay replica counts differ")
        for i in range(max(len(left), len(right))):
            x, y = left[i % len(left)], right[i % len(right)]
            for src, dst, old_src, old_dst in [(x, y, a, b), (y, x, b, a)]:
                if old_dst in nodes[old_src]["producers"]:
                    result[src]["producers"][dst] = dict(nodes[old_src]["producers"][old_dst])

    # A disconnected expansion would make diffusion quantiles misleading.
    reverse = {n: [] for n in result}
    for n, v in result.items():
        for peer in v["producers"]:
            reverse[peer].append(n)
    for graph in [{n: v["producers"] for n, v in result.items()}, reverse]:
        seen = set()
        pending = [next(iter(result))]
        while pending:
            n = pending.pop()
            if n not in seen:
                seen.add(n)
                pending.extend(graph[n])
        if len(seen) != count:
            raise ValueError("Expanded graph is not strongly connected")
    return result


def main():
    here = Path(__file__).resolve().parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=here / "topologies/topology-v3-bw10.yaml")
    parser.add_argument("--nodes", type=int, default=2685)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    nodes = scale(json.loads(args.source.read_text())["nodes"], args.nodes, args.seed)
    args.out.write_text(json.dumps({"nodes": nodes}, separators=(",", ":")) + "\n")
    producers = sum(v["stake"] > 0 for v in nodes.values())
    links = sum(len(v["producers"]) for v in nodes.values())
    print(f"{args.out}: {len(nodes)} nodes, {producers} producers, "
          f"{len(nodes)-producers} relays, {links} directed links")


if __name__ == "__main__":
    main()
