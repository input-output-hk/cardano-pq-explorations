# SLH-DSA vault transaction test

The [FIPS 205 vault](../validators/slhdsa_fips_vault.ak) requires a
post-quantum signature over a spending instruction. The validator
reconstructs the instruction from the ledger's transaction context.
The [verifier](../lib/slhdsa/fips.ak) is unchanged.

The former wrapper verified a redeemer signature over `self.id`. That
cannot be constructed by the ordinary transaction-signing process:
the body includes a script-data hash that commits to the redeemer,
so its transaction ID depends on the signature. Earlier tests verified
fixed messages directly; compiling the wrapper did not test a spend.

## Authorization message

[vault_intent.ak](../lib/vault_intent.ak) defines `SpendIntent`, constructor
0, with these fields in order:

| Field | Encoding / meaning |
|---|---|
| `domain` | UTF-8 bytes `pq-vault/slh-dsa-sha2-128s/v1` |
| `network` | Immutable deployment parameter; test uses `cardano-preview:magic=2` |
| `vault` | Script hash of the consumed vault input |
| `own_ref` | Vault input reference: earlier transaction ID and output index |
| `inputs` | All normal input references, in ledger context order |
| `outputs` | Complete Plutus `Output` values, in transaction order |
| `fee` | Lovelace fee |
| `validity` | Plutus validity interval, including bound inclusivity |

The message is `SHA-256(serialiseData(SpendIntent))`, signed using the
SLH-DSA-SHA2-128s pure interface with empty context. The redeemer contains
only the signature. The fixed public key is supplied in validator
parameters. It cannot be replaced by the spender.

The network parameter separates signatures for deployments configured for
different networks. Plutus does not expose network magic to this validator;
deployment tooling must supply the correct domain and should never reuse it
for an unrelated chain.

Outputs commit to addresses, asset amounts, datums and reference-script
hashes as exposed by Plutus. The current transaction ID, redeemers,
script-data hash, execution-unit declarations and collateral are excluded.
The validator accepts exactly one script input; any other normal inputs
must be key-controlled. It rejects reference inputs, minting, withdrawals,
certificates, governance actions, treasury fields and required-signatory
fields. Ordinary key witnesses for funding and collateral remain allowed.
The post-quantum signature does not authenticate collateral inputs,
collateral return, transaction metadata or execution-unit declarations.
These can change without a new post-quantum signature, subject to ledger
checks, but the authorised vault inputs, outputs and fee remain fixed.
This version therefore implements a restricted spend, not arbitrary
smart-contract composition.

The fixture encoder in [plutus-encoding.mjs](plutus-encoding.mjs) matches
the mixed CBOR encoding used by `serialiseData`: definite maps and indefinite
non-empty lists. Lucid's default and fully canonical encodings each differ
from it. Successful verification in both transaction evaluators checks the
off-chain encoding against the on-chain encoding for this fixture.

## Construction and test scope

The test fixes normal inputs, outputs, fee and validity before signing.
It then inserts the PQ signature, computes the script-data hash, computes
the transaction ID and adds the ordinary Ed25519 collateral witness.
Execution units are declared with a fixed margin, so evaluation does not
require changing the signed fee. A wallet that changes a signed field
must generate a new PQ signature.

[vault-test.mjs](vault-test.mjs) uses a public deterministic test key and
synthetic initial UTxOs. It builds a complete Conway transaction with a
7,856-byte signature and runs it through the [Scalus 1.4.1 ledger emulator](https://scalus.org/docs/testing/js-emulator)'s
phase-1 and phase-2 checks. Its protocol parameters are the package's
bundled Preview configuration, exported with each run. No network provider,
real wallet or funds are used. This is local emulator evidence; a Cardano
node or public-testnet deployment has not been tested.

The successful fixture spends one 1,000-ADA vault UTxO, pays 600 ADA and
397 ADA to two key addresses, pays a deliberately conservative 3-ADA fee,
and leaves its separate 10-ADA collateral UTxO unspent. The off-chain
fixture encoder supports these ADA-only enterprise outputs without datums
or reference scripts; it is not a general wallet implementation. The
validator commits to complete output values, with additional unit tests
for datum and reference-script changes.

The suite rejects altered destinations, amounts, fees, validity, a different
vault UTxO, tampered or empty signatures, a signature under another network
domain, replay after a successful spend, and an incorrect script-data hash.
The first eight must fail during script validation, not merely because of
an unbalanced transaction or a bad ordinary witness. A second valid case
changes the execution-unit declaration and therefore the transaction ID,
while keeping the same signed instruction and PQ signature.
The suite also accepts a spend with an extra key-controlled funding input
and rejects adding that input and its change without a new PQ signature.
Unit tests check rejection of each unsupported transaction field listed
above.

## Run

Requires Aiken v1.1.21, Python 3 and Node.js 20 or later. From the experiment
directory:

```sh
npm ci --ignore-scripts
aiken build
aiken check
npm run test:vault
aiken tx simulate build/vault-test/spend.cbor \
  build/vault-test/inputs.cbor build/vault-test/outputs.cbor \
  --zero-time 1666656000000 --zero-slot 0 --slot-length 1000
```

The Python signer imports the existing FIPS 205 implementation. Its keys
are public test fixtures and must never hold real funds. The run writes
transaction CBOR, the signed instruction, resolved inputs, protocol
parameters and a result summary to ignored `build/vault-test/`.

## Recorded result, 29 October 2026

All 115 Aiken unit tests passed. The local transaction suite passed both
positive cases and ten rejection cases. The accepted transaction was
10,995 bytes, with a 2,543-byte parameterized script CBOR. Scalus measured
8,350,322 memory units and 3,664,999,247 CPU steps under its recorded
protocol-version-11 parameters. The fixed declarations were 14,000,000
memory units and 8,000,000,000 CPU steps.

Aiken's independent transaction simulation also accepted it, measuring
8,350,322 memory units and 3,664,694,132 CPU steps with its default cost
model. These costs include the wrapper and instruction checks; they do
not replace the earlier standalone verifier measurements. Neither sample
establishes a worst-case cost over all signatures or transaction shapes.

