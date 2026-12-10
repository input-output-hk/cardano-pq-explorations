# Chain growth from PQ block headers

Blocks are produced at a fixed rate, so every byte added to the block
header is a cost the chain pays whether or not there is traffic. A
post-quantum KES signature is several times the size of today's, and a
post-quantum VRF proof may add several kB more. This note computes how
much more chain mainnet produces per year for each candidate header
size, and how large the header becomes relative to the block body.
Arithmetic only, no chain data. Written 2026-09-17; reproduce from the
chain-growth folder with `python header-growth/header_growth.py`.

## Method

Blocks arrive at a protocol-fixed rate: active slot coefficient 0.05 and
one slot per second give 4,320 blocks a day and 1.58 M a year. Header
bytes per year are therefore block count times header size, whatever
the traffic: **1.58 GB a year for every kB of header**.

Header today is ~870 B by CDDL arithmetic. A PQ candidate header is the
sum of four components, with sizes from the PQ-PRAOS §5 table:

| Component | Today | PQ candidate |
|---|---:|---|
| KES signature | 448 B | as measured in [pq-kes](../../pq-kes/): LMS W=4 2,756 B (hash-based candidate), ML-DSA-44 3,924 B (lattice candidate), LMS W=8 1,700 B (size fallback) |
| Op cert | ~112 B | unchanged, see below |
| VRF key, output and proof | 176 B | unchanged, or swept to 5, 10 and 20 kB, since no PQ VRF is chosen |
| Everything else | ~150 B | unchanged |

The op cert is kept at today's size on purpose. Its cold signature will
eventually be post-quantum, but the certificate only needs to travel in
the block that introduces a new KES key.
[opcert-rotations](../opcert-rotations/PQ-OPCERT-ROTATIONS.md) measured
that about 0.4% of headers follow a rotation, so even a 3.7 kB ML-DSA-44
certificate with its cold verification key, carried on rotation only,
adds ~14 B per header on average, 22 MB a year. That does not move chain
growth and is left out.

## Results

| Header | Size | vs today's header | Header as share of a full 90,112 B body | Header GB/yr |
|---|---:|---:|---:|---:|
| Today (CDDL) | 870 B | 1.0x | 1.0% | 1.4 |
| LMS W=4, VRF as today | 3,194 B | 3.7x | 3.5% | 5.0 |
| ML-DSA-44, VRF as today | 4,362 B | 5.0x | 4.8% | 6.9 |
| LMS W=8, VRF as today | 2,138 B | 2.5x | 2.4% | 3.4 |
| LMS W=4, VRF 5 kB | 8,018 B | 9.2x | 8.9% | 12.6 |
| LMS W=4, VRF 10 kB | 13,018 B | 15.0x | 14.4% | 20.5 |
| LMS W=4, VRF 20 kB | 23,018 B | 26.5x | 25.5% | 36.3 |

The script prints the full grid: three KES schemes, four VRF sizes, all
five §5 sweep points.

## What this says

- The part we control is small. With the VRF proof unchanged, the
  header is 3.5% of a full body for the hash-based KES and 4.8% for the
  lattice one, against 1% today. In absolute terms headers go from 1.4
  to 5.0 or 6.9 GB a year.
- The VRF proof size decides the rest. Each 5 kB of proof adds 7.9 GB a
  year and 5.5 points of body share. At 10 kB the header is 14 to 16% of
  a full body.
- Real blocks are not full, so real shares are higher. Header bytes are
  fixed while body bytes scale with traffic: at 10% utilization every
  share in the table is roughly ten times larger, and the 3,194 B
  hash-based header is a quarter of the block. With zero traffic the
  header is the whole block, so the "Header GB/yr" column is also the
  floor of chain growth: 1.4 GB a year today, 5 to 7 GB with a PQ KES
  and today's VRF, 20 GB with a 10 kB proof.

Two notes. The VRF sweep replaces the whole 176 B of key, output and
proof, not the proof alone. And every PQ candidate exceeds the current
1,100 B header limit, so any of them also needs that limit raised.
