import assert from "node:assert/strict";
import test from "node:test";
import { maskingProposal, spectrumPath } from "../src/spectrum-utils.ts";

test("FFT path preserves measured coordinates and drops corrupt bins", () => {
  assert.equal(spectrumPath([20, 200, 2000, 20000], [0, -30, -60, -90], 20, 20000, -90, 300, 90), "M0.00 0.00 L100.00 30.00 L200.00 60.00 L300.00 90.00");
  assert.equal(spectrumPath([20, 200, 2000, 20000], [3, NaN, -500, Infinity], 20, 20000, -90, 300, 90), "M0.00 0.00 M200.00 90.00");
  assert.equal(spectrumPath([20, 200], [-30, -60], 0, 20000, -90, 300, 90), "");
  assert.equal(spectrumPath([20, 200, 2000], [-10, -20, -30], 200, 2000, -90, 300, 90), "M0.00 20.00 L300.00 30.00");
});

const project = () => ({
  tracks: [{ id: "vocal", role: "lead_vocal", name: "Lead Vocal" }, { id: "guitar", role: "guitar", name: "Guitar" }],
  mix: { tracks: { vocal: { eq: Array.from({ length: 8 }, (_, i) => ({ enabled: i < 4 })) }, guitar: { eq: Array.from({ length: 8 }, (_, i) => ({ enabled: i < 5 })) } } },
});
const candidate = { a: "vocal", b: "guitar", region: [1000, 2500], severity: "Medium", score: 0.15, note: "Possible overlap" };

test("Masking proposal protects vocal, uses a free band, and never mutates the mix", () => {
  const state = project();
  const original = JSON.stringify(state);
  const plan = maskingProposal(state, candidate);
  assert.equal(plan.confidence, "Experimental");
  assert.equal(plan.actions.length, 4);
  assert.ok(plan.actions.every((action) => action.track_id === "guitar" && action.processor === "eq" && action.parameter.startsWith("5.") && Number.isFinite(action.value)));
  assert.equal(plan.actions.find((action) => action.parameter.endsWith("gain")).value, -1.2);
  assert.equal(plan.actions.find((action) => action.parameter.endsWith("frequency")).value, 1581);
  assert.equal(JSON.stringify(state), original);
});

test("Masking proposal rejects invented tracks, unsafe frequencies, and occupied EQ", () => {
  assert.throws(() => maskingProposal(project(), { ...candidate, a: "../../Windows/System32" }), /tracks/);
  assert.throws(() => maskingProposal(project(), { ...candidate, region: [-20, 1000] }), /inválida/);
  assert.throws(() => maskingProposal(project(), { ...candidate, region: [1000, Infinity] }), /inválida/);
  const state = project();
  state.mix.tracks.guitar.eq.forEach((eq) => { eq.enabled = true; });
  assert.throws(() => maskingProposal(state, candidate), /já estão em uso/);
});
