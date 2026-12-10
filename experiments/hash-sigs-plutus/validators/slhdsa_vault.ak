//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for the SLH-DSA-128s-shaped simplified verifier
//// in slhdsa/simplified.ak. This verifier does not conform to FIPS 205.

use cardano/transaction.{OutputReference, Transaction}
use slhdsa/simplified as slhdsa

validator vault(pk_root: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: ByteArray,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    slhdsa.verify(self.id, redeemer, pk_root)
  }

  else(_) {
    fail
  }
}
