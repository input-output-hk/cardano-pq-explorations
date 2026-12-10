use aiken/interval
use cardano/address
use cardano/assets
use cardano/certificate
use cardano/governance
use cardano/transaction.{InlineDatum, Input, NoDatum, Output, OutputReference}
use vault_intent

const vault = #"11111111111111111111111111111111111111111111111111111111"

const recipient = #"22222222222222222222222222222222222222222222222222222222"

const network = "cardano-preview:magic=2"

const own_ref =
  OutputReference {
    transaction_id: #"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    output_index: 0,
  }

fn sample() {
  transaction.Transaction {
    ..transaction.placeholder,
    inputs: [
      Input {
        output_reference: own_ref,
        output: Output {
          address: address.from_script(vault),
          value: assets.from_lovelace(1000000000),
          datum: NoDatum,
          reference_script: None,
        },
      },
    ],
    outputs: [
      Output {
        address: address.from_verification_key(recipient),
        value: assets.from_lovelace(997000000),
        datum: NoDatum,
        reference_script: None,
      },
    ],
    fee: 3000000,
  }
}

test supports_single_vault() {
  vault_intent.supported(own_ref, sample()) == vault
}

test digest_excludes_current_id_and_redeemer() {
  let tx = sample()
  let other_redeemer: Data = #"0123"
  let changed =
    transaction.Transaction {
      ..tx,
      id: #"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      redeemers: [Pair(transaction.Spend(own_ref), other_redeemer)],
    }
  vault_intent.digest(network, vault, own_ref, tx) == vault_intent.digest(
    network,
    vault,
    own_ref,
    changed,
  )
}

test commits_to_domain_input_outputs_fee_and_validity() {
  let tx = sample()
  expect [output] = tx.outputs
  let original = vault_intent.digest(network, vault, own_ref, tx)
  and {
    original != vault_intent.digest("different-network", vault, own_ref, tx),
    original != vault_intent.digest(network, recipient, own_ref, tx),
    original != vault_intent.digest(
      network,
      vault,
      OutputReference { ..own_ref, output_index: 1 },
      tx,
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction { ..tx, inputs: [] },
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction { ..tx, fee: 3000001 },
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction { ..tx, outputs: [] },
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction {
        ..tx,
        outputs: [Output { ..output, value: assets.from_lovelace(996000000) }],
      },
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction {
        ..tx,
        outputs: [Output { ..output, datum: InlineDatum(#"01") }],
      },
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction {
        ..tx,
        outputs: [Output { ..output, reference_script: Some(vault) }],
      },
    ),
    original != vault_intent.digest(
      network,
      vault,
      own_ref,
      transaction.Transaction { ..tx, validity_range: interval.after(1) },
    ),
  }
}

test rejects_two_script_inputs() fail {
  let tx = sample()
  expect [own] = tx.inputs
  vault_intent.supported(
    own_ref,
    transaction.Transaction {
      ..tx,
      inputs: [
        own,
        Input {
          ..own,
          output_reference: OutputReference { ..own_ref, output_index: 1 },
        },
      ],
    },
  ) == vault
}

test rejects_wrong_own_reference() fail {
  vault_intent.supported(
    OutputReference { ..own_ref, output_index: 1 },
    sample(),
  ) == vault
}

test rejects_minting() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction {
      ..sample(),
      mint: assets.from_asset(vault, #"01", 1),
    },
  ) == vault
}

test rejects_reference_inputs() fail {
  let tx = sample()
  vault_intent.supported(
    own_ref,
    transaction.Transaction { ..tx, reference_inputs: tx.inputs },
  ) == vault
}

test rejects_donation() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction { ..sample(), treasury_donation: Some(1) },
  ) == vault
}

test rejects_withdrawals() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction {
      ..sample(),
      withdrawals: [Pair(address.VerificationKey(recipient), 1)],
    },
  ) == vault
}

test rejects_certificates() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction {
      ..sample(),
      certificates: [
        certificate.RetireStakePool { stake_pool: recipient, at_epoch: 1 },
      ],
    },
  ) == vault
}

test rejects_votes() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction {
      ..sample(),
      votes: [
        Pair(
          governance.StakePool(recipient),
          [
            Pair(
              governance.GovernanceActionId {
                transaction: own_ref.transaction_id,
                proposal_procedure: 0,
              },
              governance.Yes,
            ),
          ],
        ),
      ],
    },
  ) == vault
}

test rejects_proposals() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction {
      ..sample(),
      proposal_procedures: [
        governance.ProposalProcedure {
          deposit: 1,
          return_address: address.VerificationKey(recipient),
          governance_action: governance.NicePoll,
        },
      ],
    },
  ) == vault
}

test rejects_current_treasury_amount() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction { ..sample(), current_treasury_amount: Some(1) },
  ) == vault
}

test rejects_extra_signatories() fail {
  vault_intent.supported(
    own_ref,
    transaction.Transaction { ..sample(), extra_signatories: [recipient] },
  ) == vault
}
