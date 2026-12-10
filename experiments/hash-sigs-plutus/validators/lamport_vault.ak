//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for Lamport verification with a public-key commitment
//// as a validator parameter. One-time-key usage is not enforced.

use cardano/transaction.{OutputReference, Transaction}
use lamport

validator vault(pk_commit: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: (ByteArray, ByteArray),
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    let (sig, comp) = redeemer
    lamport.verify(self.id, sig, comp, pk_commit)
  }

  else(_) {
    fail
  }
}
