//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for RFC 8554 LM-OTS verification.

use cardano/transaction.{OutputReference, Transaction}
use lmots

pub type Redeemer {
  c: ByteArray,
  y: ByteArray,
}

validator vault(ident: ByteArray, k_pub: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: Redeemer,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    lmots.verify(self.id, 0, redeemer.c, redeemer.y, ident, k_pub)
  }

  else(_) {
    fail
  }
}
