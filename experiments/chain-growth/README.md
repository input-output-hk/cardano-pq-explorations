# chain-growth

How much faster the Cardano chain grows once its signatures are
post-quantum, measured on mainnet data. Post-quantum signatures are 20
to 40 times larger than today's, and they sit in the block header (KES
signature, VRF proof, operational certificate) and in every transaction
witness. The experiments here size each of those components today,
inflate them to candidate post-quantum sizes, and work out what that
does to chain growth, to block headers and to today's transaction and
block limits.

Start with the summary, then the report for the component of interest:

- [PQ-CHAIN-GROWTH-SUMMARY.md](PQ-CHAIN-GROWTH-SUMMARY.md): the main
  results and conclusions across all three components.
- [PQ-HEADER-GROWTH.md](header-growth/PQ-HEADER-GROWTH.md): header
  bytes per year for each candidate KES scheme and VRF proof size.
- [PQ-OPCERT-ROTATIONS.md](opcert-rotations/PQ-OPCERT-ROTATIONS.md):
  chain growth since 2025 and how often pools change their operational
  certificate, which decides whether it can leave the header.
- [PQ-TX-WITNESS-GROWTH.md](transaction-witnesses/PQ-TX-WITNESS-GROWTH.md):
  what mainnet transactions are made of, and how they fare with
  post-quantum witnesses against the transaction and block limits.

Each report's folder holds the scripts that produced it, plain Python
with no dependencies, with run instructions in the report. Inputs land
in `data/` and results in `out/`; neither is committed.
