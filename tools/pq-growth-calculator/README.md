# PQ chain growth calculator

An interactive page that shows, to an order of magnitude, how Cardano's
chain growth, block size, transaction throughput and block propagation
change once its signatures are post-quantum. The user picks a size for
each signature (KES, VRF, operational certificate, transaction witness)
and a traffic scenario; the page draws the header, the chain growth per
year, the transactions that no longer fit today's limits, the throughput
a full block keeps and the propagation delay the extra bytes cost.

The numbers come from the measurements in
[experiments/chain-growth](../../experiments/chain-growth/) and
[experiments/mainnet-block-propagation](../../experiments/mainnet-block-propagation/).
The page opens on today's sizes, so every figure reads 1.0x until a
post-quantum choice is made; "Reset to PQ defaults" sets LMS W=8 KES, a
3 kB VRF, an ML-DSA-44 op cert carried on key change and a Falcon-512
witness. The headline case of
[PQ-CHAIN-GROWTH-SUMMARY.md](../../experiments/chain-growth/PQ-CHAIN-GROWTH-SUMMARY.md),
LMS W=4 KES, ML-DSA-44 op cert on change and a 3.5 kB witness, gives
55 GB a year against 11 today. The summary says 56 because its header
rows keep today's 112 B op cert in every header on top of the on-change
PQ certificate; the calculator counts the certificate once. The build is a
single HTML file deployed through GitHub Pages.

## Use

```sh
npm install
npm run dev        # local server with live reload
npm run build      # type-check, then dist/index.html, one self-contained file
npm test           # model fixtures and page wiring
```

`dist/index.html` opens from disk, no server needed. The address bar holds
the configuration, so a URL can be pasted into a discussion.

## Publishing

[.github/workflows/pages.yml](../../.github/workflows/pages.yml) installs
dependencies, runs the tests, builds the page, and deploys it to GitHub
Pages on pushes to `main` that change this folder or the workflow. It can
also be run manually from the Actions tab.

Before the first deployment, open the repository's **Settings → Pages**
and set **Source** to **GitHub Actions**. Commit and push the calculator
and workflow to `main`, or run **Publish PQ chain growth calculator** from
the Actions tab once the workflow is on `main`.

The default site address is
https://input-output-hk.github.io/cardano-pq-explorations/.
The deployment job reports the actual published URL. The app uses relative
asset paths and includes its code and data in `dist/index.html`, so it
works under the repository's Pages path without additional configuration.

## Layout

```
data/
  presets.json          hand-maintained: scheme sizes, header constants, protocol limits, propagation slopes; each with its source
  export_data.py        stdlib Python; builds calculator-data.json from the chain-growth survey outputs
  calculator-data.json  generated and committed: transaction and block histograms per period, survey estimates as test fixtures, data window
src/
  model.ts              the model, pure functions from inputs to results
  model.test.ts         reproduces the reports: header rows exactly, transaction figures within 1% of the survey estimates
  main.ts               the page: inputs, tiles, tables, three charts, URL state
  ui.test.ts            page wiring against the real markup, chart library mocked
index.html              markup, styles and the plain-language explanation of the model
```

## The model

Header bytes per year are header size times the protocol's 1.58 M blocks a
year. The header is KES signature plus VRF plus operational certificate
plus 106 B of everything else, the remainder that makes today's components
sum to the 870 B CDDL figure. The certificate is carried either in every
header or only in the 0.38% of headers that change the KES key, its size
times 0.0038 on average.

Transactions are inflated one by one: each sampled mainnet transaction
grows by its signature count times the extra bytes of one witness
(the chosen size minus today's 96 B), nothing else changes. Summing gives
the growth of the transaction stream and the mean transaction size;
comparing each inflated transaction to the transaction limit and each
sampled block to the block limit gives the shares that no longer fit.
Throughput kept at full blocks is today's mean size over the inflated
mean size, counting bytes only. The page ships the sample as histograms:
transactions by class, signature count and 64 B size bin with weighted
count and byte sum, blocks by 512 B body bin and signature count. Byte
totals are therefore exact and the shares over a limit are interpolated
inside a bin; `export_data.py --check` shows the worst error against the
exact per-transaction computation is under 1%.

A traffic scenario is a mainnet period (recent, Alonzo peak, Babbage, all
since Shelley) with a volume multiplier, "full blocks" (recent traffic
scaled until every block is full), or custom traffic (a mean size and a
mean signature count, which gives growth and throughput but no tail
figures). Propagation is the mainnet slope, 7.3 ms per kB until 95% of relays
have the block, applied to the bytes a block gains on top of the 0.94 s
a full block takes today.

Not modelled, and said so on the page: larger addresses or key hashes
under PQ credentials, packing, execution budgets, verification cost,
changes in traffic the migration might cause, and ΔQ. Figures show two
significant digits.

## Regenerating the data

The raw inputs stay in the chain-growth experiment and are not committed:
run its survey first (see
[PQ-TX-WITNESS-GROWTH.md](../../experiments/chain-growth/transaction-witnesses/PQ-TX-WITNESS-GROWTH.md)),
then

```sh
python3 data/export_data.py --check
npm test
```

The export imports `read_frame` and `era_of` from the survey's own
`survey.py`, so the frame validation and era bounds cannot drift. The
transaction class rule (Plutus, native, plain) is repeated in
`export_data.py`, and the test against the survey's estimates is what
catches a divergence. If the survey moves to new epochs, pass
`--recent-from` and `--last-date` to match, and update the period labels
in `PERIODS`.

Header sizes, presets and propagation slopes are constants in
`presets.json`; each entry names the report it comes from. Adding a
scheme is one line there.
