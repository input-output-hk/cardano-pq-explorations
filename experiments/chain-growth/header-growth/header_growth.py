"""Chain growth from header size: arithmetic against a full block.

No data input. Blocks arrive at a protocol-fixed rate
(active slot coefficient 0.05, one slot per second), so header bytes per
year are that rate times header size. Bodies are compared at the block
body limit (90,112 B), which makes the header share a proportion of a
full block and independent of how busy the chain happens to be.

Run:  python header-growth/header_growth.py
"""

ACTIVE_SLOT_COEFF = 0.05
BLOCKS_PER_YEAR = ACTIVE_SLOT_COEFF * 86_400 * 365   # 1,576,800
MAX_BODY = 90_112          # maxBlockBodySize, mainnet
MAX_HEADER = 1_100         # maxBlockHeaderSize, mainnet
HEADER_TODAY = 870         # CDDL arithmetic, PQ-PRAOS §5 (D12: not yet measured)

# Header components, bytes, per the PQ-PRAOS §5 table.
OTHER = 150
OPCERT = 112               # as today: hot vkey 32 + counter 8 + period 8 + Ed25519 sig 64
# A 3.7 kB PQ op cert (ML-DSA-44 signature plus cold key) carried only when
# a pool rotates its KES key (about 0.4% of headers) adds ~14 B per header
# on average and is left out.
KES = {"LMS W=8": 1_700, "LMS W=4": 2_756, "ML-DSA-44": 3_924}   # measured in pq-kes
VRF_TODAY = 176            # vk 32 + output 64 + ECVRF proof 80
VRF = {"VRF as today": VRF_TODAY, "VRF 5 kB": 5_000, "VRF 10 kB": 10_000, "VRF 20 kB": 20_000}
SWEEP = [2_500, 5_000, 10_000, 20_000, 30_000]   # PQ-PRAOS §5 diffusion sweep


def gb(b):
    return b / 1e9


def row(name, header):
    hdr_yr = header * BLOCKS_PER_YEAR
    return (name, header, header / HEADER_TODAY, header / MAX_BODY, gb(hdr_yr))


def table(title, rows):
    print(f"\n{title}\n")
    print("| Header | Size | vs today's header | Header as share of a full body | Header GB/yr |")
    print("|---|---:|---:|---:|---:|")
    for name, h, x, share, hg in rows:
        print(f"| {name} | {h:,} B | {x:.1f}x | {share:.1%} | {hg:.1f} |")


def main():
    print(f"Blocks per year: {BLOCKS_PER_YEAR:,.0f} (f = {ACTIVE_SLOT_COEFF}, 365 days)")
    print(f"Each kB of header: {gb(1000 * BLOCKS_PER_YEAR):.2f} GB/yr")
    print(f"Header today: {HEADER_TODAY} B of a {MAX_HEADER} B limit; "
          f"{HEADER_TODAY / MAX_BODY:.2%} of a full body; {gb(HEADER_TODAY * BLOCKS_PER_YEAR):.2f} GB/yr")
    print(f"Full body: {MAX_BODY:,} B, {gb(MAX_BODY * BLOCKS_PER_YEAR):.0f} GB/yr")

    table("Today", [row("Today (CDDL)", HEADER_TODAY)])
    table("PQ KES, op cert as today, VRF swept",
          [row(f"{k}, {v}", ks + OPCERT + vs + OTHER) for k, ks in KES.items() for v, vs in VRF.items()])
    table("PQ-PRAOS §5 diffusion sweep sizes", [row("Sweep point", h) for h in SWEEP])


if __name__ == "__main__":
    main()
