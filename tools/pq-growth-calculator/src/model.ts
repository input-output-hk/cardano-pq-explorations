/**
 * The whole model: pure functions from inputs to results, no DOM.
 *
 * Header growth is arithmetic: the header is the sum of its components and
 * the chain produces a protocol-fixed number of blocks a year. Transaction
 * growth inflates every sampled mainnet transaction by its own signature
 * count times the extra bytes of a post-quantum witness, then asks how much
 * traffic that adds and how much of it still fits today's limits. Propagation
 * is a measured cost per kB of block.
 *
 * Everything is an order-of-magnitude estimate; see README.md for what the
 * model leaves out.
 */
import presets from "../data/presets.json";
import data from "../data/calculator-data.json";

export { presets, data };

export type PeriodKey = keyof typeof data.periods;
export type TxClass = "plain" | "native" | "plutus";
export const TX_CLASSES: TxClass[] = ["plain", "native", "plutus"];
export const CLASS_LABELS: Record<TxClass, string> = {
  plain: "Plain, no scripts",
  native: "Native scripts",
  plutus: "Plutus",
};

/** Where the traffic comes from: a mainnet period, or two numbers typed by hand. */
export type TrafficProfile =
  | { kind: "mainnet"; period: PeriodKey; multiplier: number }
  | { kind: "synthetic"; meanTxBytes: number; sigsPerTx: number; txsPerDay: number };

export interface Inputs {
  kesBytes: number;
  vrfBytes: number;
  opcertBytes: number;
  opcertOnChangeOnly: boolean;
  witnessBytes: number;
  maxTxSize: number;
  maxBlockBodySize: number;
  traffic: TrafficProfile;
}

export const BLOCKS_PER_DAY = presets.protocol.activeSlotCoefficient * presets.protocol.slotsPerDay; // 4,320
export const BLOCKS_PER_YEAR = BLOCKS_PER_DAY * 365; // 1,576,800
const { maxTxSize: MAX_TX_TODAY, maxBlockBodySize: MAX_BODY_TODAY } = presets.protocol;
const SIG_TODAY = data.sigBytesToday; // 96 B of key and signature a PQ witness replaces

/** The page opens on today's sizes; every figure then reads 1.0x until a PQ choice is made. */
export const DEFAULT_INPUTS: Inputs = {
  kesBytes: presets.header.kesToday,
  vrfBytes: presets.header.vrfToday,
  opcertBytes: presets.header.opcertToday,
  opcertOnChangeOnly: false, // today the certificate travels in every header
  witnessBytes: SIG_TODAY,
  maxTxSize: MAX_TX_TODAY,
  maxBlockBodySize: MAX_BODY_TODAY,
  traffic: { kind: "mainnet", period: "recent", multiplier: 1 },
};

/** The "PQ defaults" button: LMS W=8 KES, 3 kB VRF, ML-DSA-44 op cert on change, Falcon-512 witness. */
export const PQ_DEFAULTS: Inputs = { ...DEFAULT_INPUTS, kesBytes: 1700, vrfBytes: 3000, opcertBytes: 3732, opcertOnChangeOnly: true, witnessBytes: 1563 };

export interface HeaderResult {
  today: number;
  size: number; // bytes, average per header
  components: { kes: number; vrf: number; opcert: number; other: number };
  gbPerYear: number;
  gbPerYearToday: number;
  opcertGbPerYear: number; // as configured
  opcertGbPerYearEveryHeader: number; // for comparison
}

export function headerResult(i: Inputs): HeaderResult {
  const h = presets.header;
  const opcert = i.opcertOnChangeOnly ? i.opcertBytes * h.opcertChangeShare : i.opcertBytes;
  const size = i.kesBytes + i.vrfBytes + opcert + h.other;
  return {
    today: h.today,
    size,
    components: { kes: i.kesBytes, vrf: i.vrfBytes, opcert, other: h.other },
    gbPerYear: gb(size * BLOCKS_PER_YEAR),
    gbPerYearToday: gb(h.today * BLOCKS_PER_YEAR),
    opcertGbPerYear: gb(opcert * BLOCKS_PER_YEAR),
    opcertGbPerYearEveryHeader: gb(i.opcertBytes * BLOCKS_PER_YEAR),
  };
}

export interface ClassResult {
  cls: TxClass;
  txShare: number;
  meanTxBytes: number;
  sigsPerTx: number;
  growthFactor: number; // PQ bytes / today's bytes
  capacityKept: number; // transactions a full block carries, PQ / today
  txOverLimit: number; // share of transactions larger than maxTxSize once inflated
}

export interface TxResult {
  distributional: boolean; // false for a synthetic profile: tail figures are null
  periodLabel: string;
  days: number;
  txsPerDay: number;
  meanTxBytes: number;
  meanTxBytesPq: number;
  sigsPerTx: number;
  growthFactor: number;
  capacityKept: number;
  bodyForSameThroughput: number; // body size carrying as many transactions as a full 90 kB block does today
  txPerSecondFullBlocksToday: number; // full blocks at today's limit, today's mean transaction
  txPerSecondFullBlocksPq: number; // full blocks at the chosen limit, inflated mean transaction
  gbPerYearToday: number;
  gbPerYear: number;
  bodyUtilizationToday: number; // offered body bytes / capacity at today's limit
  bodyUtilizationPq: number; // same, inflated, at the chosen limit
  txOverLimit: number | null;
  blocksOverLimit: number | null; // at the measured block composition, multiplier ignored
  meanBodyBytesToday: number;
  meanBodyBytesPq: number;
  classes: ClassResult[]; // empty for synthetic
}

type Cell = [sigs: number, bin: number, count: number, bytes: number];
type BlockCell = [bin: number, sigs: number, count: number];

/** Share of a bin's mass above a threshold, taking the bin as uniform. */
function shareOver(bin: number, width: number, threshold: number): number {
  const hi = (bin + 1) * width;
  if (hi <= threshold) return 0;
  return Math.min(1, (hi - threshold) / width);
}

function classTotals(cells: Cell[], extra: number, maxTx: number) {
  let n = 0, bytes = 0, bytesPq = 0, sigs = 0, over = 0;
  for (const [s, bin, count, b] of cells) {
    n += count;
    bytes += b;
    bytesPq += b + count * s * extra;
    sigs += count * s;
    over += count * shareOver(bin, data.txBin, maxTx - s * extra);
  }
  return { n, bytes, bytesPq, sigs, over };
}

export function txResult(i: Inputs): TxResult {
  const extra = i.witnessBytes - SIG_TODAY;
  const t = i.traffic;
  if (t.kind === "synthetic") {
    const meanPq = t.meanTxBytes + t.sigsPerTx * extra;
    const growth = meanPq / t.meanTxBytes;
    const bytesPerYear = t.meanTxBytes * t.txsPerDay * 365;
    return {
      distributional: false,
      periodLabel: "Custom traffic",
      days: 0,
      txsPerDay: t.txsPerDay,
      meanTxBytes: t.meanTxBytes,
      meanTxBytesPq: meanPq,
      sigsPerTx: t.sigsPerTx,
      growthFactor: growth,
      capacityKept: 1 / growth,
      bodyForSameThroughput: growth * MAX_BODY_TODAY,
      txPerSecondFullBlocksToday: txPerSecondFullBlocks(MAX_BODY_TODAY, t.meanTxBytes),
      txPerSecondFullBlocksPq: txPerSecondFullBlocks(i.maxBlockBodySize, meanPq),
      gbPerYearToday: gb(bytesPerYear),
      gbPerYear: gb(bytesPerYear * growth),
      bodyUtilizationToday: bytesPerYear / 365 / BLOCKS_PER_DAY / MAX_BODY_TODAY,
      bodyUtilizationPq: (bytesPerYear * growth) / 365 / BLOCKS_PER_DAY / i.maxBlockBodySize,
      txOverLimit: null,
      blocksOverLimit: null,
      meanBodyBytesToday: t.meanTxBytes * t.txsPerDay / BLOCKS_PER_DAY,
      meanBodyBytesPq: meanPq * t.txsPerDay / BLOCKS_PER_DAY,
      classes: [],
    };
  }

  const p = data.periods[t.period];
  const m = t.multiplier;
  const per = TX_CLASSES.map((cls) => ({ cls, ...classTotals(p.classes[cls] as Cell[], extra, i.maxTxSize) }));
  const all = per.reduce(
    (a, c) => ({ n: a.n + c.n, bytes: a.bytes + c.bytes, bytesPq: a.bytesPq + c.bytesPq, sigs: a.sigs + c.sigs, over: a.over + c.over }),
    { n: 0, bytes: 0, bytesPq: 0, sigs: 0, over: 0 },
  );
  let blocksOver = 0;
  for (const [bin, sigs, count] of p.blockCells as BlockCell[]) {
    blocksOver += count * shareOver(bin, data.blockBin, i.maxBlockBodySize - sigs * extra);
  }
  const growth = all.bytesPq / all.bytes;
  const bodyPq = p.bodyBytes + p.blockWitnesses * extra; // measured framing kept, key and signature payloads replaced
  return {
    distributional: true,
    periodLabel: p.label,
    days: p.days,
    txsPerDay: (m * all.n) / p.days,
    meanTxBytes: all.bytes / all.n,
    meanTxBytesPq: all.bytesPq / all.n,
    sigsPerTx: all.sigs / all.n,
    growthFactor: growth,
    capacityKept: 1 / growth,
    bodyForSameThroughput: growth * MAX_BODY_TODAY,
    txPerSecondFullBlocksToday: txPerSecondFullBlocks(MAX_BODY_TODAY, all.bytes / all.n),
    txPerSecondFullBlocksPq: txPerSecondFullBlocks(i.maxBlockBodySize, all.bytesPq / all.n),
    gbPerYearToday: gb((m * all.bytes * 365) / p.days),
    gbPerYear: gb((m * all.bytesPq * 365) / p.days),
    bodyUtilizationToday: (m * p.bodyBytes) / p.blocks / MAX_BODY_TODAY,
    bodyUtilizationPq: (m * bodyPq) / p.blocks / i.maxBlockBodySize,
    txOverLimit: all.over / all.n,
    blocksOverLimit: blocksOver / p.blocks,
    meanBodyBytesToday: (m * p.bodyBytes) / p.blocks,
    meanBodyBytesPq: (m * bodyPq) / p.blocks,
    classes: per.map((c) => ({
      cls: c.cls,
      txShare: c.n / all.n,
      meanTxBytes: c.bytes / c.n,
      sigsPerTx: c.sigs / c.n,
      growthFactor: c.bytesPq / c.bytes,
      capacityKept: c.bytes / c.bytesPq,
      txOverLimit: c.over / c.n,
    })),
  };
}

/** Transactions a second when every block is full: bytes only, no packing or execution budgets. */
function txPerSecondFullBlocks(bodyLimit: number, meanTxBytes: number): number {
  return (BLOCKS_PER_DAY * bodyLimit) / meanTxBytes / 86_400;
}

/** Traffic multiplier that fills every block to today's body limit, for the "full blocks" scenario. */
export function fullBlockMultiplier(period: PeriodKey): number {
  const p = data.periods[period];
  return MAX_BODY_TODAY / (p.bodyBytes / p.blocks);
}

/** Arrival at 95% of relays: an empty block with a PQ header, and a full block with PQ signatures, against today's. */
export interface PropagationResult {
  msPerKbP95: number;
  emptyBlockMsToday: number; // measured, about 0.46 s
  fullBlockMsToday: number; // measured, about 0.94 s
  headerAddedBytes: number; // only the header grows: an empty block
  headerAddedMs: number;
  headerMs: number;
  fullBodyBytesPq: number; // a full 90 kB body inflated to carry the same transactions
  fullBlockAddedBytes: number; // header growth plus body growth
  fullBlockAddedMs: number;
  fullBlockMs: number;
}

export function propagationResult(h: HeaderResult, tx: TxResult): PropagationResult {
  const { msPerKbP95, emptyBlockP95MsToday, fullBlockP95MsToday } = presets.propagation;
  const header = h.size - h.today;
  const fullBodyPq = MAX_BODY_TODAY * tx.growthFactor;
  const full = header + (fullBodyPq - MAX_BODY_TODAY);
  const headerMs = (header / 1000) * msPerKbP95;
  const fullMs = (full / 1000) * msPerKbP95;
  return {
    msPerKbP95,
    emptyBlockMsToday: emptyBlockP95MsToday,
    fullBlockMsToday: fullBlockP95MsToday,
    headerAddedBytes: header,
    headerAddedMs: headerMs,
    headerMs: emptyBlockP95MsToday + headerMs,
    fullBodyBytesPq: fullBodyPq,
    fullBlockAddedBytes: full,
    fullBlockAddedMs: fullMs,
    fullBlockMs: fullBlockP95MsToday + fullMs,
  };
}

export interface Results {
  header: HeaderResult;
  tx: TxResult;
  propagation: PropagationResult;
  totalGbPerYear: number;
  totalGbPerYearToday: number;
}

export function compute(i: Inputs): Results {
  const header = headerResult(i);
  const tx = txResult(i);
  return {
    header,
    tx,
    propagation: propagationResult(header, tx),
    totalGbPerYear: header.gbPerYear + tx.gbPerYear,
    totalGbPerYearToday: header.gbPerYearToday + tx.gbPerYearToday,
  };
}

/** Witness-size sweep for the chart: the same inputs with the witness varied. */
export function sweep(i: Inputs, witnessSizes: number[]) {
  return witnessSizes.map((w) => {
    const r = txResult({ ...i, witnessBytes: w });
    return { witnessBytes: w, capacityKept: r.capacityKept, txOverLimit: r.txOverLimit, gbPerYear: r.gbPerYear };
  });
}

function gb(bytes: number): number {
  return bytes / 1e9;
}
