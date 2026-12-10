//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for XMSS verification with RFC 8391 keyed and
//// masked hashing. The datum records the lowest unused leaf index;
//// continuing-output checks are not implemented.

use cardano/transaction.{OutputReference, Transaction}
use xmss/rfc as xmss_rfc

pub type Redeemer {
  idx: Int,
  r: ByteArray,
  sig: ByteArray,
  auth: ByteArray,
}

validator vault(pk_root: ByteArray, seed: ByteArray) {
  spend(
    datum: Option<Int>,
    redeemer: Redeemer,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    expect Some(next_free) = datum
    and {
      redeemer.idx >= next_free,
      xmss_rfc.verify(
        self.id,
        redeemer.idx,
        redeemer.r,
        redeemer.sig,
        redeemer.auth,
        pk_root,
        seed,
      ),
    }
  }

  else(_) {
    fail
  }
}
