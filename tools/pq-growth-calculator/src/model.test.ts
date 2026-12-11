/**
 * The calculator must reproduce the chain-growth reports.
 *
 * Header rows come from PQ-HEADER-GROWTH.md. Transaction figures come from
 * the survey's own estimates, exported into calculator-data.json as fixtures;
 * the histogram is allowed one percent of relative error against them.
 */
import { describe, expect, it } from "vitest";
import {
  BLOCKS_PER_YEAR, DEFAULT_INPUTS, Inputs, PQ_DEFAULTS, PeriodKey, TxClass, compute, data, fullBlockMultiplier, headerResult, txResult,
} from "./model";

const TOL = 0.01;
const close = (actual: number, expected: number, tol = TOL) =>
  expect(Math.abs(actual - expected) / Math.abs(expected)).toBeLessThanOrEqual(tol);

/** The summary's headline case: LMS W=4 KES, VRF as today, ML-DSA-44 op cert on change, 3.5 kB witness. */
const REPORT_CASE: Inputs = { ...DEFAULT_INPUTS, kesBytes: 2756, opcertBytes: 3732, opcertOnChangeOnly: true, witnessBytes: 3500 };

const mainnet = (period: PeriodKey, witnessBytes: number, multiplier = 1): Inputs => ({
  ...REPORT_CASE, witnessBytes, traffic: { kind: "mainnet", period, multiplier },
});

describe("header", () => {
  it("produces 1.58 M blocks a year", () => expect(BLOCKS_PER_YEAR).toBe(1_576_800));

  it("today's presets sum to the 870 B header of the report", () => {
    const h = headerResult({ ...DEFAULT_INPUTS, kesBytes: 448, vrfBytes: 176, opcertBytes: 140, opcertOnChangeOnly: false });
    expect(h.size).toBe(870);
    close(h.gbPerYear, 1.4, 0.03);
  });

  // PQ-HEADER-GROWTH.md rows keep today's op cert in every header. Its table sums
  // 112 B of op cert and 150 B of other; this model has 140 B with the cold key and
  // 106 B of other so that today's presets give the 870 B CDDL header. The 16 B gap
  // is the report's own discrepancy between its CDDL figure and its component table.
  it.each([
    ["LMS W=4, VRF as today", 2756, 176, 3194, 5.0],
    ["ML-DSA-44, VRF as today", 3924, 176, 4362, 6.9],
    ["LMS W=8, VRF as today", 1700, 176, 2138, 3.4],
    ["LMS W=4, VRF 10 kB", 2756, 10000, 13018, 20.5],
    ["LMS W=4, VRF 20 kB", 2756, 20000, 23018, 36.3],
  ])("%s, op cert as today in every header", (_name, kes, vrf, size, gb) => {
    const h = headerResult({ ...DEFAULT_INPUTS, kesBytes: kes, vrfBytes: vrf, opcertBytes: 140, opcertOnChangeOnly: false });
    close(h.size, size);
    close(h.gbPerYear, gb, 0.02);
  });

  it("op cert on change: a 3.7 kB certificate adds about 14 B per header", () => {
    const h = headerResult(REPORT_CASE);
    close(h.components.opcert, 14, 0.02);
    close(h.size, 2756 + 176 + 3732 * 0.0038 + 106, 1e-9);
  });

  it("op cert on change costs 22 MB a year for ML-DSA-44, 5.9 GB in every header", () => {
    const h = headerResult(REPORT_CASE);
    close(h.opcertGbPerYear, 0.022, 0.03);
    close(h.opcertGbPerYearEveryHeader, 5.88, 0.01);
  });
});

describe("transactions reproduce the survey estimates", () => {
  const byKey = new Map(data.fixtures.map((f) => [`${f.period}|${f.cls}|${f.witness}|${f.metric}`, f.value]));
  const fx = (period: string, cls: string, witness: number, metric: string) => {
    const v = byKey.get(`${period}|${cls}|${witness}|${metric}`);
    if (v === undefined) throw new Error(`missing fixture ${period} ${cls} ${witness} ${metric}`);
    return v;
  };
  const periods = [...new Set(data.fixtures.map((f) => f.period))] as PeriodKey[];
  const cases = data.fixtures
    .filter((f) => f.cls === "all" && f.metric === "growth_factor")
    .map((f) => [f.period as PeriodKey, f.witness] as const);

  it.each(cases)("%s period, %d B witness, whole traffic", (period, w) => {
    const r = txResult(mainnet(period, w));
    close(r.meanTxBytes, fx(period, "all", w, "mean_tx_bytes"));
    close(r.sigsPerTx, fx(period, "all", w, "witnesses_per_tx"));
    close(r.growthFactor, fx(period, "all", w, "growth_factor"));
    close(r.capacityKept, fx(period, "all", w, "retained_byte_capacity"));
    close(r.txOverLimit!, fx(period, "all", w, "tx_over_limit"));
    close(r.blocksOverLimit!, fx(period, "all", w, "blocks_over_limit"));
    close(r.bodyForSameThroughput, fx(period, "all", w, "body_for_same_count_B"));
    close(r.gbPerYearToday, fx(period, "all", w, "tx_GB_year"));
    close(r.gbPerYear, fx(period, "all", w, "pq_GB_year"));
    close(r.bodyUtilizationToday, fx(period, "all", w, "body_utilization_today"));
    close(r.bodyUtilizationPq, fx(period, "all", w, "body_utilization_pq"));
    close(r.txsPerDay * data.periods[period].days / data.periods[period].blocks, fx(period, "all", w, "txs_per_block"));
  });

  it.each(["plain", "native", "plutus"] as TxClass[])("recent period, 3.5 kB witness, %s class", (cls) => {
    const c = txResult(mainnet("recent", 3500)).classes.find((x) => x.cls === cls)!;
    close(c.txShare, fx("recent", cls, 3500, "tx_share"));
    close(c.meanTxBytes, fx("recent", cls, 3500, "mean_tx_bytes"));
    close(c.sigsPerTx, fx("recent", cls, 3500, "witnesses_per_tx"));
    close(c.capacityKept, fx("recent", cls, 3500, "retained_byte_capacity"));
    close(c.txOverLimit, fx("recent", cls, 3500, "tx_over_limit"));
  });

  it("covers every period the data file ships", () => {
    expect(periods.sort()).toEqual(Object.keys(data.periods).sort());
  });
});

describe("scenarios", () => {
  // The summary's 56 GB keeps today's 112 B op cert in every header on top of the
  // on-change PQ certificate (5.0 GB of headers); counted once, headers are 4.8 GB.
  it("default inputs are today's sizes: nothing changes", () => {
    const r = compute(DEFAULT_INPUTS);
    expect(r.header.size).toBe(870);
    expect(r.tx.growthFactor).toBe(1);
    close(r.totalGbPerYearToday, 11.3, 0.02);
    expect(r.totalGbPerYear).toBe(r.totalGbPerYearToday);
  });

  it("report case: 55 GB a year against 11 today", () => {
    const r = compute(REPORT_CASE);
    close(r.header.gbPerYear, 4.81, 0.01);
    close(r.totalGbPerYear, 55.4, 0.01);
    close(r.totalGbPerYearToday, 11.3, 0.02);
  });

  it("PQ defaults: LMS W=8, 3 kB VRF, ML-DSA-44 op cert on change, Falcon-512 witness", () => {
    const r = compute(PQ_DEFAULTS);
    close(r.header.size, 1700 + 3000 + 3732 * 0.0038 + 106, 1e-9);
    expect(r.tx.growthFactor).toBeGreaterThan(2);
    expect(r.tx.growthFactor).toBeLessThan(3.3); // between the 1 kB and 2 kB sweep rows
  });

  it("full blocks: the multiplier fills every block, so utilization is 1 today", () => {
    const m = fullBlockMultiplier("recent");
    close(txResult(mainnet("recent", 3500, m)).bodyUtilizationToday, 1, 1e-9);
    close(m, 14.1, 0.02); // recent traffic uses about 7% of the body capacity
  });

  it("full blocks carry 3.9 transactions a second today, one fifth of that post-quantum", () => {
    const r = txResult(mainnet("recent", 3500));
    close(r.txPerSecondFullBlocksToday, 3.87, 0.01); // 4,320 blocks × 90,112 B / 1,164 B / 86,400 s
    close(r.txPerSecondFullBlocksPq / r.txPerSecondFullBlocksToday, r.capacityKept, 1e-9);
    const raised = txResult({ ...mainnet("recent", 3500), maxBlockBodySize: 5 * 90112 });
    close(raised.txPerSecondFullBlocksPq, 5 * r.txPerSecondFullBlocksPq, 1e-9);
  });

  it("a witness of today's size changes nothing", () => {
    const r = txResult(mainnet("recent", 96));
    expect(r.growthFactor).toBe(1);
    expect(r.gbPerYear).toBe(r.gbPerYearToday);
  });

  it("synthetic profile: mean-based figures, no tail figures", () => {
    const r = txResult({ ...REPORT_CASE, traffic: { kind: "synthetic", meanTxBytes: 1164, sigsPerTx: 1.36, txsPerDay: 22600 } });
    close(r.growthFactor, 1 + (1.36 * 3404) / 1164, 1e-9);
    expect(r.txOverLimit).toBeNull();
    expect(r.blocksOverLimit).toBeNull();
    close(r.gbPerYearToday, 1164 * 22600 * 365 / 1e9, 1e-9);
  });

  it("raising the limits lowers the shares over them", () => {
    const base = txResult(mainnet("recent", 3500));
    const raised = txResult({ ...mainnet("recent", 3500), maxTxSize: 65536, maxBlockBodySize: 360448 });
    expect(raised.txOverLimit!).toBeLessThan(base.txOverLimit!);
    expect(raised.blocksOverLimit!).toBeLessThan(base.blocksOverLimit!);
    expect(raised.bodyUtilizationPq).toBeLessThan(base.bodyUtilizationPq);
  });

  it("propagation: 7.3 ms per kB at p95", () => {
    const r = compute(REPORT_CASE);
    expect(r.propagation.headerAddedBytes).toBeCloseTo(r.header.size - 870, 6);
    close(r.propagation.headerAddedMs, (r.propagation.headerAddedBytes / 1000) * 7.3, 1e-9);
    close(r.propagation.headerMs, 460 + r.propagation.headerAddedMs, 1e-9);
    close(r.propagation.fullBlockMs, 940 + r.propagation.fullBlockAddedMs, 1e-9);
    // a full 90 kB block grows 5.1x with the 3.5 kB witness, to 460 kB, plus the header
    close(r.propagation.fullBlockAddedBytes, r.header.size - 870 + 90112 * (r.tx.growthFactor - 1), 1e-9);
    close(r.propagation.fullBodyBytesPq, 460_000, 0.01);
  });
});
