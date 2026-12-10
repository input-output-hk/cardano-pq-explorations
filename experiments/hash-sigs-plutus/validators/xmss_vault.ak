//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for simplified XMSS verification with a height-10
//// tree. The datum records the lowest unused leaf index. The wrapper checks
//// index freshness but does not enforce index advancement in continuing outputs.

use cardano/transaction.{OutputReference, Transaction}
use xmss/simplified as xmss

pub type Redeemer {
  idx: Int,
  sig: ByteArray,
  auth: ByteArray,
}

validator vault(pk_root: ByteArray) {
  spend(
    datum: Option<Int>,
    redeemer: Redeemer,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    // datum = lowest index not yet consumed (0 on first spend)
    expect Some(next_free) = datum
    and {
      redeemer.idx >= next_free,
      xmss.verify(self.id, redeemer.idx, redeemer.sig, redeemer.auth, pk_root),
    }
  }

  else(_) {
    fail
  }
}
