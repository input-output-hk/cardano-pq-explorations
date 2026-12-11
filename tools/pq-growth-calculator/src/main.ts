/**
 * The page: read inputs, run the model, fill tiles, tables and three charts,
 * keep the configuration in the URL. No framework; every dynamic element has
 * an id in index.html.
 */
import { Chart, type ChartConfiguration, type ChartDataset, type TooltipItem } from "chart.js/auto";
import {
  CLASS_LABELS, DEFAULT_INPUTS, Inputs, PeriodKey, PQ_DEFAULTS, Results, compute, data, fullBlockMultiplier, presets, sweep,
} from "./model";

type Scenario = PeriodKey | "full" | "custom";

interface UiState {
  kes: number; vrf: number; opcert: number; onChange: boolean; witness: number;
  maxTx: number; maxBody: number;
  scenario: Scenario; multiplier: number;
  meanTx: number; sigs: number; txsPerDay: number;
}

const DEFAULT_STATE: UiState = {
  kes: DEFAULT_INPUTS.kesBytes, vrf: DEFAULT_INPUTS.vrfBytes, opcert: DEFAULT_INPUTS.opcertBytes,
  onChange: DEFAULT_INPUTS.opcertOnChangeOnly, witness: DEFAULT_INPUTS.witnessBytes,
  maxTx: DEFAULT_INPUTS.maxTxSize, maxBody: DEFAULT_INPUTS.maxBlockBodySize,
  scenario: "full", multiplier: 1,
  meanTx: 1164, sigs: 1.36, txsPerDay: 22600,
};

const PQ_STATE: UiState = {
  ...DEFAULT_STATE, kes: PQ_DEFAULTS.kesBytes, vrf: PQ_DEFAULTS.vrfBytes, opcert: PQ_DEFAULTS.opcertBytes,
  onChange: PQ_DEFAULTS.opcertOnChangeOnly, witness: PQ_DEFAULTS.witnessBytes,
};

const PERIOD_KEYS = Object.keys(data.periods) as PeriodKey[];

// ---------- formatting: two significant digits, units chosen by size ----------
const sig = (x: number, n = 2) => (x === 0 ? "0" : x.toLocaleString("en-US", { minimumSignificantDigits: n, maximumSignificantDigits: n }));
const bytes = (b: number) => (b >= 1e6 ? `${sig(b / 1e6)} MB` : b >= 1000 ? `${sig(b / 1000)} kB` : `${sig(b)} B`);
const gb = (g: number) => (g >= 1000 ? `${sig(g / 1000)} TB` : g >= 0.1 ? `${sig(g)} GB` : `${sig(g * 1000)} MB`);
const pct = (x: number) => `${sig(x * 100)}%`;
const times = (x: number) => `${sig(x)}×`;
const ms = (x: number) => (Math.abs(x) >= 1000 ? `${sig(x / 1000)} s` : `${sig(x)} ms`);
const int = (x: number) => Math.round(x).toLocaleString("en-US");

// ---------- state <-> inputs ----------
function toInputs(s: UiState): Inputs {
  const traffic: Inputs["traffic"] =
    s.scenario === "custom"
      ? { kind: "synthetic", meanTxBytes: s.meanTx, sigsPerTx: s.sigs, txsPerDay: s.txsPerDay }
      : s.scenario === "full"
        ? { kind: "mainnet", period: "recent", multiplier: fullBlockMultiplier("recent") }
        : { kind: "mainnet", period: s.scenario, multiplier: s.multiplier };
  return {
    kesBytes: s.kes, vrfBytes: s.vrf, opcertBytes: s.opcert, opcertOnChangeOnly: s.onChange, witnessBytes: s.witness,
    maxTxSize: s.maxTx, maxBlockBodySize: s.maxBody, traffic,
  };
}

// ---------- state <-> URL ----------
const URL_KEYS: [keyof UiState, string][] = [
  ["kes", "kes"], ["vrf", "vrf"], ["opcert", "oc"], ["onChange", "occ"], ["witness", "w"], ["maxTx", "tx"], ["maxBody", "body"],
  ["scenario", "t"], ["multiplier", "m"], ["meanTx", "mtx"], ["sigs", "sig"], ["txsPerDay", "tpd"],
];

function readUrl(): UiState {
  const q = new URLSearchParams(location.search);
  const s: UiState = { ...DEFAULT_STATE };
  for (const [key, name] of URL_KEYS) {
    const v = q.get(name);
    if (v === null) continue;
    if (key === "scenario") {
      if (v === "full" || v === "custom" || PERIOD_KEYS.includes(v as PeriodKey)) s.scenario = v as Scenario;
    } else if (key === "onChange") {
      s.onChange = v !== "0";
    } else {
      const n = Number(v);
      if (Number.isFinite(n) && n > 0) (s as unknown as Record<string, number>)[key] = n;
    }
  }
  return s;
}

function writeUrl(s: UiState) {
  const q = new URLSearchParams();
  for (const [key, name] of URL_KEYS) {
    const v = s[key];
    const d = DEFAULT_STATE[key];
    if (v === d) continue;
    q.set(name, typeof v === "boolean" ? (v ? "1" : "0") : String(v));
  }
  const qs = q.toString();
  history.replaceState(null, "", qs ? `?${qs}` : location.pathname);
}

// ---------- DOM helpers ----------
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const input = (id: string) => $<HTMLInputElement>(id);
const select = (id: string) => $<HTMLSelectElement>(id);
const set = (id: string, text: string) => { $(id).textContent = text; };

function table(head: string[], rows: (string | number)[][], totalLast = false): string {
  const th = head.map((h) => `<th>${h}</th>`).join("");
  const tr = rows
    .map((r, i) => `<tr${totalLast && i === rows.length - 1 ? ' class="total"' : ""}>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`)
    .join("");
  return `<table><thead><tr>${th}</tr></thead><tbody>${tr}</tbody></table>`;
}

const CUSTOM = "custom";
function fillPresets(selId: string, inputId: string, list: { name: string; bytes: number }[]) {
  const sel = select(selId);
  sel.innerHTML = list.map((p) => `<option value="${p.bytes}">${p.name}</option>`).join("") + `<option value="${CUSTOM}">Custom</option>`;
  sel.addEventListener("change", () => {
    if (sel.value !== CUSTOM) { input(inputId).value = sel.value; onChange(); }
    else input(inputId).focus();
  });
  input(inputId).addEventListener("input", () => { syncPreset(selId, inputId); onChange(); });
}
function syncPreset(selId: string, inputId: string) {
  const sel = select(selId);
  const v = input(inputId).value;
  sel.value = Array.from(sel.options).some((o) => o.value === v) ? v : CUSTOM;
}

// ---------- charts ----------
const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const charts: Record<string, Chart> = {};

function chart(id: string, config: ChartConfiguration<"bar"> | ChartConfiguration<"line", { x: number; y: number }[]>) {
  charts[id]?.destroy();
  const canvas = $<HTMLCanvasElement>(id);
  charts[id] = new Chart(canvas, config as ChartConfiguration);
}

function theme() {
  Chart.defaults.color = css("--text-2");
  Chart.defaults.font.family = getComputedStyle(document.body).fontFamily;
  Chart.defaults.font.size = 12;
  Chart.defaults.borderColor = css("--grid");
}

const barOpts = (xTitle: string, xFormat: (v: number) => string): ChartConfiguration<"bar">["options"] => ({
  indexAxis: "y",
  responsive: true,
  maintainAspectRatio: false,
  plugins: {
    legend: { position: "bottom", labels: { boxWidth: 10, boxHeight: 10, usePointStyle: true, pointStyle: "rectRounded" } },
    tooltip: { callbacks: { label: (c: TooltipItem<"bar">) => ` ${c.dataset.label}: ${xFormat(Number(c.parsed.x))}` } },
  },
  scales: {
    x: { stacked: true, beginAtZero: true, grid: { color: css("--grid") }, border: { display: false },
         title: { display: true, text: xTitle }, ticks: { callback: (v) => xFormat(Number(v)) } },
    y: { stacked: true, grid: { display: false }, border: { display: false } },
  },
  datasets: { bar: { barThickness: 22, borderRadius: 3, borderSkipped: "start", borderWidth: { right: 2 }, borderColor: css("--surface") } },
});

function renderCharts(r: Results, inputs: Inputs) {
  theme();
  const [s1, s2, s3, s4] = [css("--s1"), css("--s2"), css("--s3"), css("--s4")];

  chart("cGrowth", {
    type: "bar",
    data: {
      labels: ["Today", "Post-quantum"],
      datasets: [
        { label: "Headers", data: [r.header.gbPerYearToday, r.header.gbPerYear], backgroundColor: s1 },
        { label: "Transactions", data: [r.tx.gbPerYearToday, r.tx.gbPerYear], backgroundColor: s2 },
      ],
    },
    options: barOpts("GB per year", (v) => gb(v)),
  });

  const hc = r.header.components;
  const todayC = { kes: presets.header.kesToday, vrf: presets.header.vrfToday, opcert: presets.header.opcertToday, other: presets.header.other };
  chart("cHeader", {
    type: "bar",
    data: {
      labels: ["Today", "Post-quantum"],
      datasets: [
        { label: "KES signature", data: [todayC.kes, hc.kes], backgroundColor: s1 },
        { label: "VRF", data: [todayC.vrf, hc.vrf], backgroundColor: s2 },
        { label: "Op cert, average per header", data: [todayC.opcert, hc.opcert], backgroundColor: s3 },
        { label: "Other", data: [todayC.other, hc.other], backgroundColor: s4 },
      ],
    },
    options: barOpts("bytes per header", (v) => bytes(v)),
  });

  const xs = Array.from({ length: 41 }, (_, k) => k * 250);
  const sw = sweep(inputs, xs);
  const distributional = r.tx.distributional;
  type Pt = { x: number; y: number };
  const datasets: ChartDataset<"line", Pt[]>[] = [
    { label: "Throughput kept", data: sw.map((p) => ({ x: p.witnessBytes, y: p.capacityKept * 100 })), borderColor: s1, backgroundColor: s1, pointRadius: 0, borderWidth: 2 },
  ];
  if (distributional) {
    datasets.push({ label: "Transactions over the size limit", data: sw.map((p) => ({ x: p.witnessBytes, y: (p.txOverLimit ?? 0) * 100 })), borderColor: s2, backgroundColor: s2, pointRadius: 0, borderWidth: 2 });
  }
  const chosen: Pt[] = [{ x: inputs.witnessBytes, y: r.tx.capacityKept * 100 }];
  if (distributional) chosen.push({ x: inputs.witnessBytes, y: (r.tx.txOverLimit ?? 0) * 100 });
  datasets.push({ label: "Chosen witness size", data: chosen, showLine: false, pointRadius: 6, pointHoverRadius: 7, borderWidth: 2, borderColor: css("--surface"), backgroundColor: css("--text") });
  chart("cSweep", {
    type: "line",
    data: { datasets },
    options: {
      responsive: true, maintainAspectRatio: false,
      interaction: { mode: "index", intersect: false },
      plugins: {
        legend: { position: "bottom", labels: { boxWidth: 10, boxHeight: 10, usePointStyle: true } },
        tooltip: { callbacks: { title: (items) => `Witness ${bytes(Number(items[0]?.parsed.x ?? 0))}`, label: (c) => ` ${c.dataset.label}: ${sig(Number(c.parsed.y))}%` } },
      },
      scales: {
        x: { type: "linear", min: 0, max: 10000, title: { display: true, text: "witness size, bytes" }, grid: { color: css("--grid") }, border: { display: false }, ticks: { callback: (v) => bytes(Number(v)) } },
        y: { min: 0, max: 100, title: { display: true, text: "percent" }, grid: { color: css("--grid") }, border: { display: false } },
      },
    },
  });
}

// ---------- render ----------
function render(s: UiState) {
  const inputs = toInputs(s);
  const r = compute(inputs);
  const h = r.header, t = r.tx, p = r.propagation;
  const today = presets.header;
  const mainnetToday = t.periodLabel;

  set("tTotal", gb(r.totalGbPerYear));
  set("tTotalDelta", `${times(r.totalGbPerYear / r.totalGbPerYearToday)} today's ${gb(r.totalGbPerYearToday)}` +
    (t.bodyUtilizationPq > 1 ? ", if the block limit grows to fit these transactions" : ""));
  set("tHeader", bytes(h.size));
  set("tHeaderDelta", `${times(h.size / h.today)} today's ${bytes(h.today)}`);
  set("tTx", bytes(t.meanTxBytesPq));
  set("tTxDelta", `${times(t.growthFactor)} today's ${bytes(t.meanTxBytes)}`);
  set("tCap", pct(t.capacityKept));
  set("tCapDelta", `${sig(t.txPerSecondFullBlocksPq)} tx/s at full blocks assuming ${bytes(s.maxBody)} block limit, against ${sig(t.txPerSecondFullBlocksToday)} today`);

  $("tblGrowth").innerHTML = table(
    ["Per year", "Today", "Post-quantum", "Growth"],
    [
      ["Headers", gb(h.gbPerYearToday), gb(h.gbPerYear), times(h.gbPerYear / h.gbPerYearToday)],
      ["Transactions", gb(t.gbPerYearToday), gb(t.gbPerYear), times(t.gbPerYear / t.gbPerYearToday)],
      ["Chain", gb(r.totalGbPerYearToday), gb(r.totalGbPerYear), times(r.totalGbPerYear / r.totalGbPerYearToday)],
    ],
    true,
  ) + `<p class="muted" style="font-size:13px;margin:8px 0 0">Traffic: ${mainnetToday}${t.distributional ? `, ${sig(t.txsPerDay)} transactions a day` : ""}. Body capacity used: ${pct(t.bodyUtilizationToday)} today, ${pct(t.bodyUtilizationPq)} post-quantum at the chosen block limit.</p>`;

  const opcertNote = s.onChange
    ? `${bytes(s.opcert)} only in the 0.38% of headers that change the KES key: ${gb(h.opcertGbPerYear)} a year, against ${gb(h.opcertGbPerYearEveryHeader)} if carried in every header.`
    : `${bytes(s.opcert)} in every header: ${gb(h.opcertGbPerYear)} a year. Carried only on KES key change it would be ${gb(s.opcert * 0.0038 * 1_576_800 / 1e9)}.`;
  $("tblHeader").innerHTML = table(
    ["Component", "Today", "Post-quantum"],
    [
      // exact bytes: these are the inputs and their sum, not estimates
      ["KES signature", `${int(today.kesToday)} B`, `${int(h.components.kes)} B`],
      ["VRF key, output, proof", `${int(today.vrfToday)} B`, `${int(h.components.vrf)} B`],
      ["Op cert, average per header", `${int(today.opcertToday)} B`, `${int(h.components.opcert)} B`],
      ["Everything else", `${int(today.other)} B`, `${int(h.components.other)} B`],
      ["Header", `${int(h.today)} B`, `${int(h.size)} B`],
      ["Header bytes per year", gb(h.gbPerYearToday), gb(h.gbPerYear)],
    ],
  ) + `<p class="muted" style="font-size:13px;margin:8px 0 0">Op cert: ${opcertNote}</p>`;

  if (t.distributional) {
    $("tblTx").innerHTML = table(
      ["", "Today", "Post-quantum"],
      [
        ["Mean transaction", bytes(t.meanTxBytes), bytes(t.meanTxBytesPq)],
        ["Signatures per transaction", sig(t.sigsPerTx, 3), sig(t.sigsPerTx, 3)],
        [`Transactions over the ${bytes(s.maxTx)} limit`, s.maxTx >= 16384 ? "none" : "n/a", pct(t.txOverLimit ?? 0)],
        [`Blocks over the ${bytes(s.maxBody)} body limit, as produced`, s.maxBody >= 90112 ? "none" : "n/a", pct(t.blocksOverLimit ?? 0)],
        ["Body capacity used, offered bytes over capacity", pct(t.bodyUtilizationToday), pct(t.bodyUtilizationPq)],
      ],
    );
    $("txWarn").textContent =
      (t.bodyUtilizationPq > 1 ? `This traffic needs ${times(t.bodyUtilizationPq)} the body bytes the chain can carry at the chosen block limit. ` : "") +
      "Shares over the limits are counted at the measured block composition; the multiplier does not change them.";
  } else {
    $("tblTx").innerHTML = table(
      ["", "Today", "Post-quantum"],
      [
        ["Mean transaction", bytes(t.meanTxBytes), bytes(t.meanTxBytesPq)],
        ["Signatures per transaction", sig(t.sigsPerTx, 3), sig(t.sigsPerTx, 3)],
        ["Body capacity used, offered bytes over capacity", pct(t.bodyUtilizationToday), pct(t.bodyUtilizationPq)],
      ],
    );
    $("txWarn").textContent = "Custom traffic has no size distribution, so the shares of transactions and blocks over the limits cannot be computed. Pick a mainnet period for those.";
  }

  const classRows = t.classes.map((c) => [CLASS_LABELS[c.cls], pct(c.txShare), bytes(c.meanTxBytes), sig(c.sigsPerTx, 3), pct(c.capacityKept), pct(c.txOverLimit)]);
  classRows.push(["All", "100%", bytes(t.meanTxBytes), sig(t.sigsPerTx, 3), pct(t.capacityKept), t.txOverLimit === null ? "n/a" : pct(t.txOverLimit)]);
  $("tblClasses").innerHTML = table(["Class", "Share of txs", "Mean size", "Sigs / tx", "Throughput kept", "Over tx limit"], classRows, true) +
    `<p class="muted" style="font-size:13px;margin:8px 0 0">Full blocks carry ${sig(t.txPerSecondFullBlocksToday)} transactions a second today and ${sig(t.txPerSecondFullBlocksPq)} post-quantum at the chosen block limit. Keeping today's count needs a ${bytes(t.bodyForSameThroughput)} block body, or ${sig(t.growthFactor)} times the blocks.</p>`;

  $("tblProp").innerHTML = table(
    ["Time until 95% of relays have the block", "Bytes added", "Today", "Post-quantum", "Added"],
    [
      [`Empty block, header ${bytes(h.today)} to ${bytes(h.size)}`, bytes(p.headerAddedBytes), ms(p.emptyBlockMsToday), ms(p.headerMs), `+${ms(p.headerAddedMs)}`],
      [`Full block, body ${bytes(90112)} to ${bytes(p.fullBodyBytesPq)} for the same transactions`, bytes(p.fullBlockAddedBytes), ms(p.fullBlockMsToday), ms(p.fullBlockMs), `+${ms(p.fullBlockAddedMs)}`],
    ],
  ) + `<p class="muted" style="font-size:13px;margin:8px 0 0">The empty block row shows the header cost alone; the full block row assumes the limit grows so a block keeps carrying today's transactions. Praos assumes blocks propagate within 5 s.</p>`;

  renderCharts(r, inputs);
}

// ---------- wiring ----------
let state: UiState = readUrl();

function pushStateToForm(s: UiState) {
  input("kes").value = String(s.kes); syncPreset("kesPreset", "kes");
  input("vrf").value = String(s.vrf); syncPreset("vrfPreset", "vrf");
  input("opcert").value = String(s.opcert); syncPreset("opcertPreset", "opcert");
  input("witness").value = String(s.witness); syncPreset("witnessPreset", "witness");
  input("occChange").checked = s.onChange;
  input("occEvery").checked = !s.onChange;
  select("scenario").value = s.scenario;
  input("multiplier").value = String(s.multiplier);
  input("meanTx").value = String(s.meanTx);
  input("sigs").value = String(s.sigs);
  input("txsPerDay").value = String(s.txsPerDay);
  input("maxTx").value = String(s.maxTx);
  input("maxBody").value = String(s.maxBody);
  updateTrafficFields(s);
}

function updateTrafficFields(s: UiState) {
  $("customFields").classList.toggle("hidden", s.scenario !== "custom");
  $("multiplierField").classList.toggle("hidden", s.scenario === "custom" || s.scenario === "full");
  const hint =
    s.scenario === "custom" ? "Two numbers instead of the mainnet sample. Recent mainnet: 1,164 B, 1.36 signatures, 22,600 transactions a day."
    : s.scenario === "full" ? `Recent traffic scaled ${sig(fullBlockMultiplier("recent"))} times, until every block is full at today's limit.`
    : `Mainnet sample, epochs ${data.periods[s.scenario].epochs[0]} to ${data.periods[s.scenario].epochs[1]}. The multiplier scales how many transactions arrive a day; 2 means twice the traffic of the same kind.`;
  set("trafficHint", hint);
}

const num = (id: string, fallback: number) => {
  const v = Number(input(id).value);
  return Number.isFinite(v) && v > 0 ? v : fallback;
};

function readForm(): UiState {
  return {
    kes: num("kes", DEFAULT_STATE.kes), vrf: num("vrf", DEFAULT_STATE.vrf), opcert: num("opcert", DEFAULT_STATE.opcert),
    onChange: input("occChange").checked, witness: num("witness", DEFAULT_STATE.witness),
    maxTx: num("maxTx", DEFAULT_STATE.maxTx), maxBody: num("maxBody", DEFAULT_STATE.maxBody),
    scenario: select("scenario").value as Scenario, multiplier: num("multiplier", 1),
    meanTx: num("meanTx", DEFAULT_STATE.meanTx), sigs: Number(input("sigs").value) >= 0 ? Number(input("sigs").value) : DEFAULT_STATE.sigs,
    txsPerDay: num("txsPerDay", DEFAULT_STATE.txsPerDay),
  };
}

function onChange() {
  state = readForm();
  updateTrafficFields(state);
  writeUrl(state);
  render(state);
}

function init() {
  fillPresets("kesPreset", "kes", presets.presets.kes);
  fillPresets("vrfPreset", "vrf", presets.presets.vrf);
  fillPresets("opcertPreset", "opcert", presets.presets.opcert);
  fillPresets("witnessPreset", "witness", presets.presets.witness);

  const sc = select("scenario");
  sc.innerHTML =
    PERIOD_KEYS.map((k) => `<option value="${k}">${data.periods[k].label}</option>`).join("") +
    `<option value="full">Full blocks, recent mix</option><option value="custom">Custom traffic</option>`;

  for (const id of ["occChange", "occEvery", "scenario", "multiplier", "meanTx", "sigs", "txsPerDay", "maxTx", "maxBody"]) {
    $(id).addEventListener(id === "scenario" || id.startsWith("occ") ? "change" : "input", onChange);
  }
  const resetTo = (s: UiState) => { state = { ...s }; pushStateToForm(state); writeUrl(state); render(state); };
  $("reset").addEventListener("click", () => resetTo(DEFAULT_STATE));
  $("resetPq").addEventListener("click", () => resetTo(PQ_STATE));
  window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener("change", () => render(state));

  const w = data.dataWindow;
  set("footer", `Mainnet data to ${w.lastDate}: transactions sampled from epochs ${w.firstEpoch} to ${w.lastEpoch}, recent window from epoch ${w.recentFromEpoch}; block propagation from epochs 634 to 653. Data file generated ${data.generated}.`);

  pushStateToForm(state);
  render(state);
}

if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
else init();
