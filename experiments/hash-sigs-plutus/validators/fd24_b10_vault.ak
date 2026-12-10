//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for FD24 B-10 (h24 d3 w16, 2^20 signing budget).
//// Signatures are 4,368 bytes; public keys are 32 bytes (PK.seed || PK.root).

use cardano/transaction.{OutputReference, Transaction}
use fd24/verify as fd24

validator vault(pk_seed: ByteArray, pk_root: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: ByteArray,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    fd24.verify_b10(self.id, redeemer, pk_seed, pk_root)
  }

  else(_) {
    fail
  }
}
