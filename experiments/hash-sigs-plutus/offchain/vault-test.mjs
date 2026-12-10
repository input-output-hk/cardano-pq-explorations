// Local emulator test. All keys and genesis UTxOs are public test fixtures.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { CML, Constr, Data, applyParamsToScript, validatorToAddress, validatorToScriptHash } from '@lucid-evolution/lucid';
import { CardanoInfo, Emulator, Utxo, Value } from 'scalus';
import { serialiseData } from './plutus-encoding.mjs';

process.on('uncaughtException', e => { console.error(e.message, e.logs ?? []); process.exit(1); });

const hex = bytes => Buffer.from(bytes).toString('hex');
const bytes = s => Buffer.from(s, 'hex');
const textHex = s => Buffer.from(s).toString('hex');
const c = (tag, fields = []) => new Constr(tag, fields);
const list = (Type, elements) => { const l = Type.new(); elements.forEach(x => l.add(x)); return l; };
const domain = textHex('pq-vault/slh-dsa-sha2-128s/v1');
const network = textHex('cardano-preview:magic=2');
const info = CardanoInfo.preview();
const slotTime = n => BigInt(info.slotConfig.zeroTime + (n - info.slotConfig.zeroSlot) * info.slotConfig.slotLength);
const resultDir = 'build/vault-test';
mkdirSync(resultDir, { recursive: true });

function signer(request) {
  const p = spawnSync('python3', ['offchain/test_signer.py'], {
    input: JSON.stringify(request), encoding: 'utf8', maxBuffer: 1024 * 1024, timeout: 60_000,
  });
  if (p.error) throw p.error;
  assert.equal(p.status, 0, p.stderr);
  return JSON.parse(p.stdout);
}
console.log('Generating public test key...');
const key = signer({ action: 'public-key' });
const blueprint = JSON.parse(readFileSync('plutus.json'));
const compiled = blueprint.validators.find(v => v.title === 'slhdsa_fips_vault.vault.spend').compiledCode;
const validator = { type: 'PlutusV3', script: applyParamsToScript(compiled, [network, key.pkSeed, key.pkRoot]) };
const vaultHash = validatorToScriptHash(validator);
const vaultAddress = validatorToAddress('Preview', validator);
const carrier = CML.PrivateKey.from_normal_bytes(bytes('11'.repeat(32)));
const carrierHash = carrier.to_public().hash().to_hex();
const addressFor = h => CML.EnterpriseAddress.new(0, CML.Credential.new_pub_key(CML.Ed25519KeyHash.from_hex(h))).to_address().to_bech32();
const carrierAddress = addressFor(carrierHash);
const recipientHash = '22'.repeat(28);
const recipientAddress = addressFor(recipientHash);
const ownRef = { txHash: 'aa'.repeat(32), outputIndex: 0 };
const collateralRef = { txHash: 'cc'.repeat(32), outputIndex: 0 };
const input = r => CML.TransactionInput.new(CML.TransactionHash.from_hex(r.txHash), BigInt(r.outputIndex));
const outputRefData = r => c(0, [r.txHash, BigInt(r.outputIndex)]);
const utxo = (r, address, amount) => new Utxo(r.txHash, r.outputIndex, address, new Value(amount));
const vaultUtxo = utxo(ownRef, vaultAddress, 1_000_000_000n).withInlineDatum(bytes(Data.to(c(0))));
const collateralUtxo = utxo(collateralRef, carrierAddress, 10_000_000n);
const emulator = Emulator.create(info, { slot: 100, utxos: [vaultUtxo, collateralUtxo] });
const pparams = emulator.getProtocolParameters();
writeFileSync(`${resultDir}/protocol-parameters.json`, pparams.toBlockfrostJson());
const costModels = CML.CostModels.from_json(JSON.stringify({ '2': pparams.costModels.PlutusV3 }));
const base = {
  ownRef, inputs: [ownRef], fee: 3_000_000n, lower: 90, upper: 200,
  outputs: [
    { keyHash: recipientHash, address: recipientAddress, coin: 600_000_000n },
    { keyHash: carrierHash, address: carrierAddress, coin: 397_000_000n },
  ],
};

// Explicit Aiken/Plutus Data encoding for this ADA-only, enterprise-address
// fixture. This is not a generic wallet encoder. The validator commits to full
// Output values; the fixture contains no output datum or reference script.
function intentData(spec, net = network, vault = vaultHash) {
  const outputData = o => c(0, [
    c(0, [c(0, [o.keyHash]), c(1)]),
    new Map([['', new Map([['', o.coin]])]]), c(0), c(1),
  ]);
  const validity = c(0, [
    c(0, [c(1, [slotTime(spec.lower)]), c(1)]),
    c(0, [c(1, [slotTime(spec.upper)]), c(0)]),
  ]);
  return c(0, [domain, net, vault, outputRefData(spec.ownRef),
    spec.inputs.map(outputRefData), spec.outputs.map(outputData), spec.fee, validity]);
}
function digest(spec, net, vault) {
  return createHash('sha256').update(bytes(serialiseData(intentData(spec, net, vault)))).digest('hex');
}
const message = digest(base);
console.log('Signing spending instruction...');
const signature = signer({ action: 'sign', message, pkRoot: key.pkRoot }).signature;
assert.equal(signature.length / 2, 7856);

function transaction(spec, sig = signature, { memory = 14_000_000n, steps = 8_000_000_000n, bodyEdit } = {}) {
  const outputs = spec.outputs.map(o => CML.TransactionOutput.new(CML.Address.from_bech32(o.address), CML.Value.from_coin(o.coin)));
  const body = CML.TransactionBody.new(list(CML.TransactionInputList, spec.inputs.map(input)), list(CML.TransactionOutputList, outputs), spec.fee);
  body.set_validity_interval_start(BigInt(spec.lower));
  body.set_ttl(BigInt(spec.upper));
  body.set_collateral_inputs(list(CML.TransactionInputList, [input(collateralRef)]));
  body.set_total_collateral(10_000_000n);
  const redeemersMap = CML.MapRedeemerKeyToRedeemerVal.new();
  redeemersMap.insert(CML.RedeemerKey.new(CML.RedeemerTag.Spend, 0n), CML.RedeemerVal.new(CML.PlutusData.from_cbor_hex(Data.to(sig)), CML.ExUnits.new(memory, steps)));
  const redeemers = CML.Redeemers.new_map_redeemer_key_to_redeemer_val(redeemersMap);
  body.set_script_data_hash(CML.hash_script_data(redeemers, costModels));
  if (bodyEdit) bodyEdit(body);
  const witnesses = CML.TransactionWitnessSet.new();
  witnesses.set_redeemers(redeemers);
  witnesses.set_plutus_v3_scripts(list(CML.PlutusV3ScriptList, [CML.PlutusV3Script.from_cbor_hex(validator.script)]));
  witnesses.set_vkeywitnesses(list(CML.VkeywitnessList, [CML.make_vkey_witness(CML.hash_transaction(body), carrier)]));
  return CML.Transaction.new(body, witnesses, true);
}

const tx = transaction(base);
writeFileSync(`${resultDir}/spend.cbor`, tx.to_cbor_hex());
writeFileSync(`${resultDir}/intent.cbor`, serialiseData(intentData(base)));
const resolved = [vaultUtxo, collateralUtxo].map(u => CML.TransactionUnspentOutput.from_cbor_bytes(u.toCbor()));
writeFileSync(`${resultDir}/inputs.cbor`, '82' + resolved.map(u => u.input().to_cbor_hex()).join(''));
writeFileSync(`${resultDir}/outputs.cbor`, '82' + resolved.map(u => u.output().to_cbor_hex()).join(''));
console.log('Evaluating compiled validator with the ledger-generated context...');
const budget = emulator.evaluateTx(tx.to_cbor_bytes());
console.log('Budget:', budget.map(b => ({ tag: b.tag, memory: String(b.budget.memory), steps: String(b.budget.steps) })));
const acceptedLedger = emulator.snapshot();
const result = acceptedLedger.submitTx(tx.to_cbor_bytes());
assert.equal(result.isSuccess, true, `${result.errorRule}: ${result.error}`);
assert.equal(acceptedLedger.getUtxos({ outRefs: [ownRef] }).length, 0);
assert.equal(acceptedLedger.getUtxos({ address: recipientAddress })[0].value.coin, 600_000_000n);
assert.equal(acceptedLedger.getUtxos({ outRefs: [collateralRef] }).length, 1);
const results = [{ name: 'valid spend', accepted: true }];

function reject(name, candidate, ledger = emulator, expectedRule = 'ScriptFailure') {
  const r = ledger.snapshot().submitTx(candidate.to_cbor_bytes());
  assert.equal(r.isSuccess, false, `${name}: unexpectedly accepted`);
  if (expectedRule) assert.equal(r.errorRule, expectedRule, `${name}: ${r.error}`);
  results.push({ name, accepted: false, rule: r.errorRule, error: r.error });
  console.log(`Rejected ${name}: ${r.errorRule}`);
}

const changedDestination = { ...base, outputs: [
  { ...base.outputs[0], keyHash: carrierHash, address: carrierAddress }, base.outputs[1],
] };
reject('destination changed', transaction(changedDestination));
reject('amounts changed with value conserved', transaction({ ...base, outputs: [
  { ...base.outputs[0], coin: 599_000_000n }, { ...base.outputs[1], coin: 398_000_000n },
] }));
reject('fee changed with value conserved', transaction({ ...base, fee: 3_000_001n, outputs: [
  base.outputs[0], { ...base.outputs[1], coin: 396_999_999n },
] }));
reject('validity interval changed', transaction({ ...base, upper: 201 }));
const otherRef = { ...ownRef, outputIndex: 1 };
const otherLedger = emulator.snapshot();
otherLedger.addUtxo(utxo(otherRef, vaultAddress, 1_000_000_000n).withInlineDatum(bytes(Data.to(c(0)))));
reject('signature reused for another vault UTxO', transaction({ ...base, ownRef: otherRef, inputs: [otherRef] }), otherLedger);
reject('tampered PQ signature', transaction(base, (signature.startsWith('00') ? '01' : '00') + signature.slice(2)));
reject('empty PQ signature', transaction(base, ''));
const wrongDomainSignature = signer({ action: 'sign', message: digest(base, textHex('other-network')), pkRoot: key.pkRoot }).signature;
reject('signature for another network domain', transaction(base, wrongDomainSignature));

// Neither the context's current transaction ID nor redeemer execution budgets
// form part of the instruction. Both change when ex units are changed.
const alternativeBudgetTx = transaction(base, signature, { memory: 14_000_001n });
assert.notEqual(CML.hash_transaction(tx.body()).to_hex(), CML.hash_transaction(alternativeBudgetTx.body()).to_hex());
assert.equal(emulator.snapshot().submitTx(alternativeBudgetTx.to_cbor_bytes()).isSuccess, true);
results.push({ name: 'same intent, different script-data hash and transaction ID', accepted: true });

// An ordinary key input may fund the spend when it is included in the intent.
// Keep the vault input first in ledger order, matching its redeemer index.
const fundingRef = { txHash: 'bb'.repeat(32), outputIndex: 0 };
const fundedLedger = emulator.snapshot();
fundedLedger.addUtxo(utxo(fundingRef, carrierAddress, 5_000_000n));
const funded = {
  ...base,
  inputs: [ownRef, fundingRef],
  outputs: [base.outputs[0], { ...base.outputs[1], coin: 402_000_000n }],
};
const fundedSignature = signer({ action: 'sign', message: digest(funded), pkRoot: key.pkRoot }).signature;
const fundedTx = transaction(funded, fundedSignature);
const fundedAcceptedLedger = fundedLedger.snapshot();
const fundedResult = fundedAcceptedLedger.submitTx(fundedTx.to_cbor_bytes());
assert.equal(fundedResult.isSuccess, true, `${fundedResult.errorRule}: ${fundedResult.error}`);
assert.equal(fundedAcceptedLedger.getUtxos({ outRefs: [ownRef, fundingRef] }).length, 0);
assert.equal(fundedAcceptedLedger.getUtxos({ address: carrierAddress }).some(u => u.value.coin === 402_000_000n), true);
assert.equal(fundedAcceptedLedger.getUtxos({ outRefs: [collateralRef] }).length, 1);
results.push({ name: 'valid spend with key-controlled funding input', accepted: true });
reject('funding input and change added without new PQ signature', transaction(funded), fundedLedger);

reject('replay after successful spend', tx, acceptedLedger, 'UtxoNotAvailable');
reject('incorrect script-data hash', transaction(base, signature, {
  bodyEdit: body => body.set_script_data_hash(CML.ScriptDataHash.from_hex('00'.repeat(32))),
}), emulator, 'InvalidScriptDataHash');

const summary = {
  scope: 'Local Scalus ledger emulator; no node or public testnet submission',
  scalus: '1.4.1', aiken: blueprint.preamble.compiler,
  protocolMajorVersion: pparams.protocolMajorVersion,
  scriptCborBytes: bytes(validator.script).length,
  scriptHash: vaultHash,
  transactionBytes: tx.to_cbor_bytes().length,
  signatureBytes: signature.length / 2,
  feeLovelace: base.fee.toString(),
  declaredBudget: { memory: '14000000', steps: '8000000000' },
  measuredBudget: budget.map(b => ({ memory: String(b.budget.memory), steps: String(b.budget.steps) })),
  txHash: result.txHash,
  sourceSha256: Object.fromEntries([
    'validators/slhdsa_fips_vault.ak', 'lib/vault_intent.ak',
    'lib/slhdsa/fips.ak', 'offchain/vault-test.mjs',
    'offchain/plutus-encoding.mjs', 'offchain/test_signer.py',
    'gen_vectors_fips205.py', 'package-lock.json',
  ].map(path => [path, createHash('sha256').update(readFileSync(path)).digest('hex')])),
  results,
};
writeFileSync(`${resultDir}/results.json`, JSON.stringify(summary, null, 2) + '\n');
console.log(JSON.stringify(summary, null, 2));
