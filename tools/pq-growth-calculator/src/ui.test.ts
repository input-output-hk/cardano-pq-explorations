// @vitest-environment jsdom
/**
 * The page wiring, run against the real index.html markup with the chart
 * library mocked out (jsdom has no canvas). Checks that every element the
 * script expects exists, that the default screen shows the report's headline,
 * that inputs re-render, and that the URL round-trips the configuration.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("chart.js/auto", () => {
  class Chart {
    static defaults = { color: "", font: { family: "", size: 12 }, borderColor: "" };
    constructor(public canvas: unknown, public config: unknown) {}
    destroy() {}
  }
  return { Chart };
});

const html = readFileSync(resolve(process.cwd(), "index.html"), "utf8");
const body = html.slice(html.indexOf("<body>") + 6, html.indexOf("</body>"));
const text = (id: string) => document.getElementById(id)!.textContent ?? "";
const input = (id: string) => document.getElementById(id) as HTMLInputElement;
const fire = (id: string, type: string) => input(id).dispatchEvent(new Event(type, { bubbles: true }));

beforeAll(async () => {
  document.body.innerHTML = body.replace(/<script[^>]*><\/script>/, "");
  history.replaceState(null, "", "/?w=1563&t=alonzo&occ=0");
  await import("./main");
});

describe("page", () => {
  it("reads the configuration from the URL", () => {
    expect(input("witness").value).toBe("1563");
    expect((document.getElementById("witnessPreset") as HTMLSelectElement).selectedOptions[0]!.textContent).toBe("Falcon-512");
    expect(text("tblHeader")).toContain("448 B"); // inputs are shown exactly, not rounded
    expect((document.getElementById("scenario") as HTMLSelectElement).value).toBe("alonzo");
    expect(input("occEvery").checked).toBe(true);
  });

  // The summary says 56 GB: its 5.0 GB header row keeps today's 112 B op cert in every header
  // on top of the on-change PQ certificate. This model counts the certificate once, 4.8 GB.
  it("reset shows today's chain at full blocks: 140 GB a year, everything at 1.0x", () => {
    document.getElementById("reset")!.click();
    expect((document.getElementById("scenario") as HTMLSelectElement).value).toBe("full");
    expect(text("tTotal")).toBe("140 GB");
    expect(text("tTotalDelta")).toContain("1.0×");
    expect(text("tHeader")).toBe("870 B");
    expect(text("tCap")).toBe("100%");
    expect(text("tCapDelta")).toContain("3.9 tx/s at full blocks assuming 90 kB block limit, against 3.9 today");
    expect(location.search).toBe("");
  });

  it("PQ defaults: LMS W=8 KES, 3 kB VRF, ML-DSA-44 op cert on change, Falcon-512 witness", () => {
    document.getElementById("resetPq")!.click();
    expect(input("kes").value).toBe("1700");
    expect(input("vrf").value).toBe("3000");
    expect(input("occChange").checked).toBe(true);
    expect(location.search).toContain("w=1563");
    expect(text("tHeader")).toBe("4.8 kB");
    expect(text("tTotalDelta")).toContain("if the block limit grows"); // full blocks inflated exceed today's limit
  });

  it("the report's case: LMS W=4 KES, VRF as today, ML-DSA-44 op cert on change, 3.5 kB witness gives 55 GB", () => {
    for (const [id, v] of [["kes", "2756"], ["vrf", "176"], ["opcert", "3732"], ["witness", "3500"]] as const) { input(id).value = v; fire(id, "input"); }
    input("occChange").checked = true; fire("occChange", "change");
    (document.getElementById("scenario") as HTMLSelectElement).value = "recent"; fire("scenario", "change");
    expect(text("tTotal")).toBe("55 GB");
    expect(text("tTotalDelta")).not.toContain("if the block limit grows"); // recent traffic fits, 36% of capacity
    expect(text("tHeader")).toBe("3.1 kB");
    expect(text("tCap")).toBe("20%");
    expect(text("tCapDelta")).toContain("0.76 tx/s at full blocks assuming 90 kB block limit, against 3.9 today");
    expect(text("tblTx")).toContain("1.9%");
  });

  it("typing a custom witness size re-renders and marks the preset as custom", () => {
    input("witness").value = "8000";
    fire("witness", "input");
    expect((document.getElementById("witnessPreset") as HTMLSelectElement).value).toBe("custom");
    expect(text("tCap")).toBe("9.5%");
    expect(location.search).toContain("w=8000");
  });

  it("custom traffic hides tail figures and shows the custom fields", () => {
    (document.getElementById("scenario") as HTMLSelectElement).value = "custom";
    fire("scenario", "change");
    expect(document.getElementById("customFields")!.classList.contains("hidden")).toBe(false);
    expect(document.getElementById("multiplierField")!.classList.contains("hidden")).toBe(true);
    expect(text("txWarn")).toContain("cannot be computed");
    expect(text("tblTx")).not.toContain("over the");
  });

  it("full blocks uses the recent mix at full utilization", () => {
    (document.getElementById("scenario") as HTMLSelectElement).value = "full";
    fire("scenario", "change");
    expect(text("tblGrowth")).toContain("100% today");
    expect(text("trafficHint")).toContain("every block is full");
  });

  it("the footer names the data window from the data file", () => {
    expect(text("footer")).toContain("2026-09-16");
    expect(text("footer")).toContain("epochs 208 to 655");
  });
});
