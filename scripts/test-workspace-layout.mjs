// Runs the shipped TypeScript model, not a hand-copied implementation.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/workspace-layout.ts', import.meta.url), 'utf8');
const output = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText;
const { PANEL_IDS, LAYOUT_STORAGE_KEY, defaultLayout, presetLayout, sanitizeLayout, fitRect, openPanel, togglePanel, loadLayout, saveLayout, dockPanels } = await import(`data:text/javascript;base64,${Buffer.from(output).toString('base64')}`);

test('notebook defaults give AI the full-height right dock and a separate large Mix Plan', () => {
  const state = defaultLayout();
  assert.equal(state.panels.engineer.placement, 'right');
  assert.equal(state.panels.engineer.open, true);
  assert.equal(state.rightWidth, 360);
  assert.equal(state.panels.plan.placement, 'float');
  assert.equal(state.panels.plan.rect.width, 880);
  assert.equal(state.panels.plan.open, false);
  assert.equal(state.panels.mixer.placement, 'bottom');
  assert.deepEqual(state, presetLayout('notebook'));
});

test('every configured panel survives move, close, reopen and switching active dock tab', () => {
  const original = defaultLayout();
  let state = openPanel(original, 'plan', 'right');
  assert.equal(state.active.right, 'plan');
  assert.deepEqual(dockPanels(state, 'right'), ['engineer', 'plan']);
  state = togglePanel(state, 'plan');
  assert.equal(state.active.right, 'engineer');
  state = togglePanel(state, 'plan');
  assert.equal(state.active.right, 'plan');
  assert.equal(state.panels.plan.placement, 'right');
  assert.equal(original.panels.plan.open, false, 'operations must not mutate caller state');
  for (const id of PANEL_IDS) {
    state = openPanel(state, id, 'float');
    const rect = { ...state.panels[id].rect };
    state = togglePanel(state, id);
    assert.equal(state.panels[id].open, false);
    state = openPanel(state, id);
    assert.deepEqual(state.panels[id].rect, rect);
    assert.equal(state.panels[id].open, true);
  }
});

test('opening an already-visible window emits a fresh activation request without touching its contents or geometry', () => {
  const first = openPanel(defaultLayout(), 'plan');
  const behind = openPanel(first, 'inspector');
  const again = openPanel(behind, 'plan');
  assert.equal(again.panels.plan.open, true);
  assert.equal(again.focusRequest.id, 'plan');
  assert.ok(again.focusRequest.sequence > behind.focusRequest.sequence);
  assert.deepEqual(again.panels, behind.panels);
  assert.deepEqual(sanitizeLayout(again).focusRequest, again.focusRequest);
  assert.equal(sanitizeLayout({ ...again, focusRequest: { id: '../../bogus', sequence: Infinity } }).focusRequest, undefined);
});

test('notebook and small-window viewport keeps all floating windows reachable and central area usable', () => {
  for (const viewport of [{ width: 1366, height: 590 }, { width: 1280, height: 540 }, { width: 1024, height: 460 }, { width: 900, height: 360 }]) {
    let state = defaultLayout();
    state.panels.inspector = { ...state.panels.inspector, open: true, placement: 'left' };
    state.leftWidth = 600; state.rightWidth = 600;
    state.panels.plan.rect = { x: 1900, y: 900, width: 2000, height: 1400 };
    state = sanitizeLayout(state, viewport);
    const left = dockPanels(state, 'left').length ? state.leftWidth + 6 : 0;
    const right = dockPanels(state, 'right').length ? state.rightWidth + 6 : 0;
    assert.ok(viewport.width - left - right >= 320, `central width at ${viewport.width}`);
    assert.ok(viewport.height - state.bottomHeight - 6 >= 160, `central height at ${viewport.height}`);
    for (const panel of Object.values(state.panels)) {
      assert.ok(panel.rect.x >= 0 && panel.rect.y >= 0);
      assert.ok(panel.rect.x + panel.rect.width <= viewport.width);
      assert.ok(panel.rect.y + panel.rect.height <= viewport.height);
    }
    assert.deepEqual(sanitizeLayout(state, viewport), state, 'sanitizing is idempotent');
  }
});

test('very small windows float docks instead of trapping panels outside the usable area', () => {
  const state = sanitizeLayout(defaultLayout(), { width: 480, height: 290 });
  assert.equal(state.panels.engineer.placement, 'float');
  assert.equal(state.panels.mixer.placement, 'float');
  assert.equal(state.panels.engineer.open, true);
  assert.equal(state.panels.mixer.open, true);
  assert.deepEqual(dockPanels(state, 'right'), []);
});

test('malformed data, non-finite dimensions, missing panels and invalid dock tabs safely recover', () => {
  const invalid = {
    version: 1, leftWidth: Infinity, rightWidth: -100, bottomHeight: NaN,
    panels: { plan: { open: true, placement: '../../bad', rect: { x: Infinity, y: -999, width: NaN, height: -5 }, maximized: 'yes' }, invented: { open: true } },
    active: { right: 'invented', bottom: 'inspector' }, secret: 'DO-NOT-PERSIST',
  };
  const state = sanitizeLayout(invalid, { width: 1024, height: 460 });
  assert.deepEqual(Object.keys(state.panels), PANEL_IDS);
  assert.equal(state.panels.plan.placement, 'float');
  assert.equal(state.panels.plan.maximized, false);
  assert.equal(state.active.right, 'engineer');
  assert.equal(state.active.bottom, 'mixer');
  assert.ok(!JSON.stringify(state).includes('DO-NOT-PERSIST'));
  for (const panel of Object.values(state.panels)) for (const n of Object.values(panel.rect)) assert.ok(Number.isFinite(n));
  assert.deepEqual(sanitizeLayout({ version: 99 }, { width: 1280, height: 580 }), sanitizeLayout(defaultLayout()));
  assert.deepEqual(sanitizeLayout(null), sanitizeLayout(defaultLayout()));
});

test('saved preferences round-trip layout only, with corruption and denied storage handled', () => {
  const data = new Map();
  const storage = { getItem: key => data.get(key) ?? null, setItem: (key, value) => data.set(key, value) };
  const state = openPanel(defaultLayout(), 'plan');
  state.panels.plan.rect = { x: 600, y: 40, width: 1200, height: 900 };
  assert.equal(saveLayout(state, storage), true);
  assert.deepEqual(loadLayout(storage), state);
  assert.deepEqual([...data.keys()], [LAYOUT_STORAGE_KEY]);
  data.set(LAYOUT_STORAGE_KEY, '{broken');
  assert.deepEqual(loadLayout(storage), defaultLayout());
  assert.equal(saveLayout(state, { setItem() { throw new Error('denied'); } }), false);
  assert.deepEqual(loadLayout({ getItem() { throw new Error('denied'); } }), defaultLayout());
});

test('review preset opens an expandable full plan; mixing preset retains accessible FX and mixer', () => {
  const review = presetLayout('review');
  assert.equal(review.panels.plan.open, true);
  assert.equal(review.panels.plan.maximized, true);
  assert.equal(review.panels.mixer.open, false);
  const mixing = presetLayout('mixing');
  assert.equal(mixing.panels.inspector.open, true);
  assert.equal(mixing.active.right, 'inspector');
  assert.equal(mixing.panels.mixer.open, true);
  assert.equal(mixing.panels.engineer.open, false);
  assert.equal(openPanel(review, 'plan', 'right').panels.plan.maximized, false, 'docking restores maximized panel');
});

test('restored windows from removed external monitor and degenerate viewport remain finite', () => {
  const rect = fitRect({ x: -5000, y: 1400, width: 1800, height: 1100 }, { width: 900, height: 360 });
  assert.deepEqual(rect, { x: 0, y: 0, width: 900, height: 360 });
  const tiny = fitRect({ x: NaN, y: Infinity, width: 0, height: 0 }, { width: 0, height: NaN });
  for (const value of Object.values(tiny)) assert.ok(Number.isFinite(value));
  assert.equal(tiny.width, 1);
});
