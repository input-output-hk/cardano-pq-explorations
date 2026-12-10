//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for WOTS+ verification with RFC 8391 keyed and
//// masked hash chains. One-time-key usage is not enforced.

use cardano/transaction.{OutputReference, Transaction}
use wots/rfc as wots_rfc

validator vault(pk_commit: ByteArray, seed: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: ByteArray,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    wots_rfc.verify(self.id, redeemer, pk_commit, seed)
  }

  else(_) {
    fail
  }
}
