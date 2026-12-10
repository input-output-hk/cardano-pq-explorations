//// "Quantum vault", ML-DSA-44 edition: funds lock to a 32-B commitment
//// to the encoded public key; spending requires an ML-DSA signature over
//// the transaction id. Stateless, unlimited-use key. NOTE: compiled for
//// size/shape measurement — the full verifier exceeds today's mainnet
//// execution budgets (see README); a deployable design would commit to
//// blake2b(pk) || blake2b(A_packed) and feed A via reference inputs.

use aiken/builtin.{blake2b_256}
use cardano/transaction.{OutputReference, Transaction}
use mldsa

validator vault(pk_commit: ByteArray) {
  spend(
    _datum: Option<Data>,
    redeemer: (ByteArray, ByteArray),
    _own_ref: OutputReference,
    self: Transaction,
  ) {
    let (pk, sig) = redeemer
    blake2b_256(pk) == pk_commit && mldsa.verify(self.id, sig, pk)
  }

  else(_) {
    fail
  }
}
