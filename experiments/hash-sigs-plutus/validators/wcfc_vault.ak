//// LEGACY MEASUREMENT WRAPPER: signing self.id in a redeemer is circular
//// through the script-data hash. Do not use as a vault. The corrected
//// spending-instruction design is in slhdsa_fips_vault.ak and offchain/README.md.
////
//// Measurement wrapper for SPHINCS+C, KN25 W+C+F+C
//// (h24 d2 w16, 2^20 signing budget). Signatures are 3,340 bytes;
//// public keys are 32 bytes (PK.seed || PK.root).

use cardano/transaction.{OutputReference, Transaction}
use wcfc/verify as wcfc

validator vault(pk_seed: ByteArray, pk_root: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: ByteArray,
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    wcfc.verify(self.id, redeemer, pk_seed, pk_root)
  }

  else(_) {
    fail
  }
}
