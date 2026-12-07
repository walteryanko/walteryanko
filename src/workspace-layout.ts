/** Device-local window preferences only. Never contains audio, project state, or AI credentials. */
export const PANEL_IDS = ['engineer', 'plan', 'mixer', 'inspector', 'editor'] as const;
export type PanelId = typeof PANEL_IDS[number];
export type Dock = 'left' | 'right' | 'bottom';
export type Placement = Dock | 'float';
export type Preset = 'notebook' | 'mixing' | 'review' | 'project';
export interface Rect { x: number; y: number; width: number; height: number }
export interface Viewport { width: number; height: number }
export interface PanelLayout { open: boolean; placement: Placement; rect: Rect; maximized: boolean }
export interface LayoutState {
  version: 1;
  panels: Record<PanelId, PanelLayout>;
  leftWidth: number;
  rightWidth: number;
  bottomHeight: number;
  active: Record<Dock, PanelId | null>;
  /** Explicit UI activation, including opening an already-visible window behind another. */
  focusRequest?: { id: PanelId; sequence: number };
}
export const LAYOUT_STORAGE_KEY = 'stempilot.workspace.v1';
const PLACEMENTS: Placement[] = ['left', 'right', 'bottom', 'float'];
const DOCKS: Dock[] = ['left', 'right', 'bottom'];
const finite = (n: unknown, fallback: number) => typeof n === 'number' && Number.isFinite(n) ? n : fallback;
export const clamp = (n: number, min: number, max: number) => Math.max(min, Math.min(max, n));
const object = (value: unknown): Record<string, unknown> => value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : {};
const FALLBACK_VIEWPORT: Viewport = { width: 1280, height: 580 };

export function defaultLayout(): LayoutState {
  return {
    version: 1, leftWidth: 320, rightWidth: 360, bottomHeight: 260,
    active: { left: null, right: 'engineer', bottom: 'mixer' },
    panels: {
      engineer: { open: true, placement: 'right', rect: { x: 470, y: 12, width: 480, height: 520 }, maximized: false },
      plan: { open: false, placement: 'float', rect: { x: 80, y: 12, width: 880, height: 520 }, maximized: false },
      mixer: { open: true, placement: 'bottom', rect: { x: 30, y: 40, width: 980, height: 390 }, maximized: false },
      inspector: { open: false, placement: 'float', rect: { x: 160, y: 20, width: 590, height: 510 }, maximized: false },
      editor: { open: false, placement: 'bottom', rect: { x: 90, y: 50, width: 980, height: 470 }, maximized: false },
    },
  };
}

export function dockPanels(layout: LayoutState, dock: Dock): PanelId[] {
  return PANEL_IDS.filter(id => layout.panels[id].open && !layout.panels[id].maximized && layout.panels[id].placement === dock);
}

export function sanitizeViewport(value: Viewport = FALLBACK_VIEWPORT): Viewport {
  return { width: Math.max(1, finite(value.width, 1280)), height: Math.max(1, finite(value.height, 580)) };
}

/** Clamp every floating titlebar and resize edge inside the usable workspace. */
export function fitRect(value: unknown, viewport: Viewport = FALLBACK_VIEWPORT, fallback: Rect = defaultLayout().panels.plan.rect): Rect {
  const r = object(value), v = sanitizeViewport(viewport);
  const width = clamp(finite(r.width, fallback.width), Math.min(320, v.width), v.width);
  const height = clamp(finite(r.height, fallback.height), Math.min(230, v.height), v.height);
  return { x: clamp(finite(r.x, fallback.x), 0, v.width - width), y: clamp(finite(r.y, fallback.y), 0, v.height - height), width, height };
}

export function sanitizeLayout(value: unknown, viewport: Viewport = FALLBACK_VIEWPORT): LayoutState {
  const defaults = defaultLayout(), raw = object(value), v = sanitizeViewport(viewport);
  // Unknown versions are not interpreted as the current format.
  if (raw.version !== 1) return sanitizeLayout(defaults, v);
  const records = object(raw.panels);
  const panels = Object.fromEntries(PANEL_IDS.map(id => {
    const p = object(records[id]), fallback = defaults.panels[id];
    return [id, {
      open: typeof p.open === 'boolean' ? p.open : fallback.open,
      placement: PLACEMENTS.includes(p.placement as Placement) ? p.placement : fallback.placement,
      rect: fitRect(p.rect, v, fallback.rect),
      maximized: typeof p.maximized === 'boolean' ? p.maximized : false,
    }];
  })) as Record<PanelId, PanelLayout>;
  const next: LayoutState = {
    version: 1, panels,
    leftWidth: clamp(finite(raw.leftWidth, defaults.leftWidth), 240, 720),
    rightWidth: clamp(finite(raw.rightWidth, defaults.rightWidth), 240, 720),
    bottomHeight: clamp(finite(raw.bottomHeight, defaults.bottomHeight), Math.min(150, v.height), Math.max(150, v.height - 166)),
    active: { left: null, right: null, bottom: null },
  };
  // At small widths, preserve a 320px central workspace. A dock that cannot fit becomes
  // a reachable floating window rather than squeezing all views into unreadable slivers.
  let left = dockPanels(next, 'left').length > 0, right = dockPanels(next, 'right').length > 0;
  const floatDock = (dock: Dock) => { for (const id of dockPanels(next, dock)) next.panels[id].placement = 'float'; };
  if (left && right && v.width - 320 - 12 < 480) { floatDock('left'); left = false; }
  if (left && v.width - 326 < 240) { floatDock('left'); left = false; }
  if (right && v.width - 326 < 240) { floatDock('right'); right = false; }
  const budget = Math.max(0, v.width - 320 - Number(left) * 6 - Number(right) * 6);
  if (left && right && next.leftWidth + next.rightWidth > budget) {
    next.leftWidth = clamp(next.leftWidth * budget / (next.leftWidth + next.rightWidth), 240, budget - 240);
    next.rightWidth = budget - next.leftWidth;
  } else {
    if (left) next.leftWidth = Math.min(next.leftWidth, budget);
    if (right) next.rightWidth = Math.min(next.rightWidth, budget);
  }
  if (v.height < 316) floatDock('bottom');
  const active = object(raw.active);
  for (const dock of DOCKS) {
    const ids = dockPanels(next, dock);
    next.active[dock] = ids.includes(active[dock] as PanelId) ? active[dock] as PanelId : ids[0] ?? null;
  }
  const request = object(raw.focusRequest);
  if (PANEL_IDS.includes(request.id as PanelId) && typeof request.sequence === 'number' && Number.isSafeInteger(request.sequence) && request.sequence >= 0) {
    next.focusRequest = { id: request.id as PanelId, sequence: request.sequence };
  }
  return next;
}

export function presetLayout(preset: Preset): LayoutState {
  if (preset === 'project') {
    const next = defaultLayout();
    next.panels.engineer.open = false;
    next.panels.mixer.open = false;
    next.panels.inspector = {...next.panels.inspector, open: true, placement: 'left'};
    next.active = {left:'inspector',right:null,bottom:null};
    next.leftWidth = 270;
    next.bottomHeight = 260;
    return next;
  }
  const next = defaultLayout();
  if (preset === 'mixing') {
    next.panels.engineer.open = false;
    next.panels.inspector = { ...next.panels.inspector, open: true, placement: 'right' };
    next.active.right = 'inspector';
    next.rightWidth = 360;
    next.bottomHeight = 285;
  } else if (preset === 'review') {
    next.panels.mixer.open = false;
    next.panels.engineer = { ...next.panels.engineer, placement: 'left' };
    next.panels.plan = { ...next.panels.plan, open: true, placement: 'float', maximized: true };
    next.active = { left: 'engineer', right: null, bottom: null };
  }
  return next;
}

export function openPanel(layout: LayoutState, id: PanelId, placement?: Placement): LayoutState {
  const next = structuredClone(layout), panel = next.panels[id];
  panel.open = true;
  if (placement) { panel.placement = placement; panel.maximized = false; }
  if (panel.placement !== 'float') next.active[panel.placement] = id;
  next.focusRequest = { id, sequence: ((next.focusRequest?.sequence ?? 0) + 1) % Number.MAX_SAFE_INTEGER };
  return next;
}

export function togglePanel(layout: LayoutState, id: PanelId): LayoutState {
  if (!layout.panels[id].open) return openPanel(layout, id);
  const next = structuredClone(layout);
  next.panels[id].open = false;
  for (const dock of DOCKS) if (next.active[dock] === id) next.active[dock] = dockPanels(next, dock)[0] ?? null;
  return next;
}

export function loadLayout(storage?: Pick<Storage, 'getItem'>): LayoutState {
  try {
    const prefs = storage ?? globalThis.localStorage;
    const raw = prefs.getItem(LAYOUT_STORAGE_KEY);
    return raw ? sanitizeLayout(JSON.parse(raw), { width: 16384, height: 16384 }) : defaultLayout();
  } catch { return defaultLayout(); }
}

export function saveLayout(layout: LayoutState, storage?: Pick<Storage, 'setItem'>): boolean {
  try {
    // Preferences are intentionally restricted to this schema. No arbitrary payload is persisted.
    const safe = sanitizeLayout(layout, { width: 16384, height: 16384 });
    (storage ?? globalThis.localStorage).setItem(LAYOUT_STORAGE_KEY, JSON.stringify(safe));
    return true;
  } catch { return false; }
}
