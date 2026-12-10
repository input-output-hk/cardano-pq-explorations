//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for simplified WOTS+ verification with a 32-byte
//// public-key commitment and 2,144-byte signatures. One-time-key usage
//// is not enforced.

use cardano/transaction.{OutputReference, Transaction}
use wots/simplified as wots

validator vault(pk_commit: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: ByteArray,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    wots.verify(self.id, redeemer, pk_commit)
  }

  else(_) {
    fail
  }
}
