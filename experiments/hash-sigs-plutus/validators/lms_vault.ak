//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for RFC 8554 LMS verification. The datum records
//// the lowest unused leaf index; continuing-output checks are not implemented.

use cardano/transaction.{OutputReference, Transaction}
use lms

pub type Redeemer {
  q: Int,
  c: ByteArray,
  y: ByteArray,
  path: ByteArray,
}

validator vault(ident: ByteArray, root: ByteArray) {
  spend(
    datum: Option<Int>,
    redeemer: Redeemer,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    expect Some(next_free) = datum
    and {
      redeemer.q >= next_free,
      lms.verify(
        self.id,
        redeemer.q,
        redeemer.c,
        redeemer.y,
        redeemer.path,
        ident,
        root,
      ),
    }
  }

  else(_) {
    fail
  }
}
