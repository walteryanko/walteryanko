import assert from "node:assert/strict";
import test from "node:test";
import { envelope, macroValue, sourceSize, spectralDensity, spectralPath } from "../src/visual-mix.ts";
import { spectralGeometry } from "../src/visual-volume.ts";

const track = (bands) => ({ metrics: { bands, active_rms_dbfs: -20, stereo_width: 0.4, spectral_centroid: 1500 } });
function widestSlice(geometry) {
  const p = geometry.getAttribute("position");
  let radius = -1, height = 0;
  for (let i = 0; i < p.count; i++) {
    const r = Math.hypot(p.getX(i), p.getZ(i));
    if (r > radius) { radius = r; height = p.getY(i); }
  }
  return height;
}

test("3D spectral body differentiates low and high frequency energy, with valid finite geometry", () => {
  const bass = spectralGeometry(track([1, 0, 0, 0, 0, 0, 0, 0]), 20);
  const air = spectralGeometry(track([0, 0, 0, 0, 0, 0, 0, 1]), 20);
  assert.ok(widestSlice(bass) < 0, "low-band body must expand in lower spectral slices");
  assert.ok(widestSlice(air) > 0, "high-band body must expand in upper spectral slices");
  for (const geometry of [bass, air, spectralGeometry(track([0, NaN, Infinity, -8]), 12)]) {
    for (const name of ["position", "color", "normal"]) assert.ok([...geometry.getAttribute(name).array].every(Number.isFinite));
    assert.ok([...geometry.getIndex().array].every(i => i < geometry.getAttribute("position").count));
    geometry.dispose();
  }
});

test("Visual macros read the shared current mix, including direct width edits and version restoration", () => {
  const project = { mix: { tracks: { voice: { width: 1.4 } }, macro_values: { voice: { prominence: 0.8, depth: 0.3 } } } };
  assert.equal(macroValue(project, "voice", "prominence"), 0.8);
  assert.equal(macroValue(project, "voice", "depth"), 0.3);
  assert.equal(macroValue(project, "voice", "width"), 0.7);
  project.mix = { tracks: { voice: { width: 0.5 } }, macro_values: {} };
  assert.equal(macroValue(project, "voice", "width"), 0.25);
  assert.equal(macroValue(project, "voice", "prominence"), 0.5);
});

test("Visual activity derives from audio meter; muted or missing samples have no invented pulse", () => {
  assert.ok(envelope(-120) < 0.00001);
  assert.ok(envelope(undefined) < 0.00001);
  assert.ok(envelope(-6) > envelope(-24));
  assert.equal(envelope(1000), 1);
  assert.ok(sourceSize(track([1]), 0) < sourceSize(track([1]), 6));
  assert.ok(spectralDensity(track(Array(8).fill(0.125))) > spectralDensity(track([1, 0, 0, 0, 0, 0, 0, 0])));
  assert.doesNotMatch(spectralPath(track([NaN, Infinity, -4]), 100, 60), /NaN|Infinity/);
});
