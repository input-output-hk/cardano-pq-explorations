//// "Quantum vault", Falcon-512 edition: funds lock to a 32-B commitment
//// to the encoded public key; spending requires a Falcon signature over
//// the transaction id, which binds the outputs (no mempool front-running).
//// Unlike the hash-based vaults, the key is stateless and unlimited-use:
//// no leaf index, no datum bookkeeping.

use aiken/builtin.{blake2b_256}
use cardano/transaction.{OutputReference, Transaction}
use falcon

validator vault(pk_commit: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: (ByteArray, ByteArray),
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    let (pk, sig) = redeemer
    blake2b_256(pk) == pk_commit && falcon.verify(self.id, sig, pk)
  }

  else(_) {
    fail
  }
}
