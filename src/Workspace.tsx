import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { Columns3, GripVertical, Maximize2, Minimize2, Move, PanelRight, PanelsTopLeft, RotateCcw, X } from 'lucide-react';
import { PANEL_IDS, clamp, defaultLayout, dockPanels, fitRect, openPanel, presetLayout, sanitizeLayout, togglePanel, type Dock, type LayoutState, type PanelId, type Placement, type Rect, type Viewport } from './workspace-layout';
import './workspace.css';

export interface WorkspacePanel { id: PanelId; title: string; content: ReactNode }
export interface WorkspaceProps { layout: LayoutState; onChange: (next: LayoutState) => void; panels: WorkspacePanel[]; children: ReactNode }
const TITLES: Record<PanelId, string> = { engineer: 'AI Mix Engineer', plan: 'Mix Plan', mixer: 'Mixer', inspector: 'Inspector / FX', editor: 'Editor de eventos' };
const PLACEMENT_LABELS: Record<Placement, string> = { left: 'Esquerda', right: 'Direita', bottom: 'Inferior', float: 'Flutuante' };
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** A stable portal host moves between slots. Docking never mounts a second Inspector or AI panel. */
function ContentSlot({ host }: { host: HTMLDivElement }) {
  const slot = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const target = slot.current;
    if (!target) return;
    const focus = document.activeElement instanceof HTMLElement && host.contains(document.activeElement) ? document.activeElement : null;
    target.append(host);
    if (focus) focus.focus({ preventScroll: true });
    return () => { if (host.parentNode === target) target.removeChild(host); };
  }, [host]);
  return <div className="workspace-content-slot" ref={slot} />;
}

function PanelTools({ id, layout, update, viewport }: { id: PanelId; layout: LayoutState; update: (next: LayoutState) => void; viewport: Viewport }) {
  const panel = layout.panels[id];
  const [sizes, setSizes] = useState(false), sizeTrigger = useRef<HTMLButtonElement>(null);
  function changeRect(partial: Partial<Rect>) {
    const next = structuredClone(layout);
    next.panels[id].rect = fitRect({ ...panel.rect, ...partial }, viewport);
    update(next);
  }
  return <div className="workspace-panel-tools" onPointerDown={e => e.stopPropagation()} onKeyDownCapture={event => {
    if (sizes && event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); setSizes(false); sizeTrigger.current?.focus(); }
  }}>
    <label className="workspace-sr-only" htmlFor={`placement-${id}`}>Posição de {TITLES[id]}</label>
    <select id={`placement-${id}`} className="workspace-placement" title={`Mover ${TITLES[id]}`} value={panel.placement} onChange={e => update(openPanel(layout, id, e.target.value as Placement))}>
      {(Object.keys(PLACEMENT_LABELS) as Placement[]).map(place => <option value={place} key={place}>{PLACEMENT_LABELS[place]}</option>)}
    </select>
    {panel.placement === 'float' && !panel.maximized && <div className="workspace-size-menu">
      <button ref={sizeTrigger} className="workspace-icon-button" aria-label={`Tamanho e posição de ${TITLES[id]}`} title="Tamanho e posição: controles de teclado" aria-expanded={sizes} onClick={() => setSizes(!sizes)}><Move size={16} /></button>
      {sizes && <div className="workspace-size-popover">
        <strong>Tamanho e posição</strong>
        {([
          ['width', 'Largura', Math.min(320, viewport.width), viewport.width],
          ['height', 'Altura', Math.min(230, viewport.height), viewport.height],
          ['x', 'Horizontal', 0, Math.max(0, viewport.width - panel.rect.width)],
          ['y', 'Vertical', 0, Math.max(0, viewport.height - panel.rect.height)],
        ] as const).map(([key, label, min, max]) => <label key={key}>{label}<output>{Math.round(panel.rect[key])} px</output><input type="range" min={min} max={max} step={1} value={panel.rect[key]} onChange={e => changeRect({ [key]: Number(e.target.value) })} /></label>)}
        <button onClick={() => { setSizes(false); sizeTrigger.current?.focus(); }}>Concluir</button>
      </div>}
    </div>}
    <button className="workspace-icon-button" title={panel.maximized ? 'Restaurar tamanho' : 'Expandir no espaço de trabalho'} aria-label={`${panel.maximized ? 'Restaurar' : 'Expandir'} ${TITLES[id]}`} onClick={() => { const next = structuredClone(layout); next.panels[id].maximized = !panel.maximized; update(next); }}>
      {panel.maximized ? <Minimize2 size={16} /> : <Maximize2 size={16} />}
    </button>
    <button className="workspace-icon-button" title="Fechar painel · reabra em Layout" aria-label={`Fechar ${TITLES[id]}`} onClick={() => { update(togglePanel(layout, id)); document.querySelector<HTMLButtonElement>('[data-workspace-menu]')?.focus(); }}><X size={17} /></button>
  </div>;
}

interface FrameProps {
  id: PanelId; title: string; host: HTMLDivElement; layout: LayoutState; update: (next: LayoutState) => void; viewport: Viewport;
  floating?: boolean; visible?: boolean; zIndex?: number;
}
function PanelFrame({ id, title, host, layout, update, viewport, floating = false, visible = true, zIndex }: FrameProps) {
  const panel = layout.panels[id], frame = useRef<HTMLElement>(null), header = useRef<HTMLDivElement>(null);
  const latest = useRef(layout); latest.current = layout;
  const gesture = useRef<{ pointer: number; x: number; y: number; rect: Rect; type: 'move' | 'resize'; target: HTMLElement } | null>(null);
  const stop = (cancel = false) => {
    const drag = gesture.current;
    if (!drag) return;
    gesture.current = null;
    if (drag.target.hasPointerCapture(drag.pointer)) drag.target.releasePointerCapture(drag.pointer);
    if (cancel) { const next = structuredClone(latest.current); next.panels[id].rect = drag.rect; update(next); }
  };
  useEffect(() => {
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape' && gesture.current) { event.preventDefault(); event.stopPropagation(); stop(true); }
    };
    document.addEventListener('keydown', escape, true);
    return () => document.removeEventListener('keydown', escape, true);
  });
  useEffect(() => {
    if (floating && visible && !document.querySelector('[role="dialog"][aria-modal="true"]')) header.current?.focus({ preventScroll: true });
  }, [floating, visible]);
  const start = (event: PointerEvent<HTMLElement>, type: 'move' | 'resize') => {
    if (!floating || panel.maximized || event.button !== 0) return;
    if (type === 'move' && (event.target as HTMLElement).closest('button,select,input,textarea,a,summary')) return;
    event.preventDefault();
    event.currentTarget.focus({ preventScroll: true });
    event.currentTarget.setPointerCapture(event.pointerId);
    gesture.current = { pointer: event.pointerId, x: event.clientX, y: event.clientY, rect: { ...panel.rect }, type, target: event.currentTarget };
  };
  const move = (event: PointerEvent<HTMLElement>) => {
    const drag = gesture.current;
    if (!drag || drag.pointer !== event.pointerId) return;
    const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
    const rect = drag.type === 'move' ? { ...drag.rect, x: drag.rect.x + dx, y: drag.rect.y + dy } : { ...drag.rect, width: drag.rect.width + dx, height: drag.rect.height + dy };
    // Resizing is anchored at the upper-left; a window cannot resize beyond the viewport.
    if (drag.type === 'resize') { rect.width = Math.min(rect.width, viewport.width - rect.x); rect.height = Math.min(rect.height, viewport.height - rect.y); }
    const next = structuredClone(latest.current); next.panels[id].rect = fitRect(rect, viewport); update(next);
  };
  const keyboard = (event: KeyboardEvent<HTMLElement>, resize = false) => {
    if (event.target !== event.currentTarget || !floating || panel.maximized) return;
    const step = event.shiftKey ? 40 : 10, rect = { ...panel.rect };
    if (event.key === 'ArrowLeft') rect[resize ? 'width' : 'x'] -= step;
    else if (event.key === 'ArrowRight') rect[resize ? 'width' : 'x'] += step;
    else if (event.key === 'ArrowUp') rect[resize ? 'height' : 'y'] -= step;
    else if (event.key === 'ArrowDown') rect[resize ? 'height' : 'y'] += step;
    else return;
    event.preventDefault(); event.stopPropagation();
    if (resize) { rect.width = Math.min(rect.width, viewport.width - rect.x); rect.height = Math.min(rect.height, viewport.height - rect.y); }
    const next = structuredClone(layout); next.panels[id].rect = fitRect(rect, viewport); update(next);
  };
  const style: CSSProperties = floating ? { left: panel.maximized ? 0 : panel.rect.x, top: panel.maximized ? 0 : panel.rect.y, width: panel.maximized ? viewport.width : panel.rect.width, height: panel.maximized ? viewport.height : panel.rect.height, zIndex } : {};
  return <section ref={frame} id={`workspace-panel-${id}`} role={floating ? 'region' : 'tabpanel'} className={`workspace-panel ${floating ? 'workspace-floating' : 'workspace-docked'} ${panel.maximized ? 'workspace-maximized' : ''}`} data-panel={id} hidden={!visible} style={style} aria-label={title}>
    <div ref={header} className="workspace-panel-titlebar" tabIndex={floating ? 0 : undefined} aria-label={floating ? `${title}. Setas movem a janela; Shift para passos maiores.` : undefined} onPointerDown={e => start(e, 'move')} onPointerMove={move} onPointerUp={() => stop()} onPointerCancel={() => stop(true)} onLostPointerCapture={() => { if (gesture.current) stop(true); }} onKeyDown={e => keyboard(e)} onDoubleClick={event => {
      if (!(event.target as HTMLElement).closest('button,input,select')) { const next = structuredClone(layout); next.panels[id].maximized = !panel.maximized; update(next); }
    }}>
      {floating ? <GripVertical className="workspace-grip" size={15} /> : <PanelsTopLeft className="workspace-grip" size={15} />}
      <strong className="workspace-panel-title">{title}</strong>
      <PanelTools id={id} layout={layout} update={update} viewport={viewport} />
    </div>
    <ContentSlot host={host} />
    {floating && !panel.maximized && <button className="workspace-resize-handle" aria-label={`Redimensionar ${title}. Use as setas; Shift para passos maiores.`} title="Arraste para redimensionar · setas quando selecionado" onPointerDown={e => start(e, 'resize')} onPointerMove={move} onPointerUp={() => stop()} onPointerCancel={() => stop(true)} onLostPointerCapture={() => { if (gesture.current) stop(true); }} onKeyDown={e => keyboard(e, true)} />}
  </section>;
}

function DockSplitter({ dock, layout, update, viewport }: { dock: Dock; layout: LayoutState; update: (next: LayoutState) => void; viewport: Viewport }) {
  const key = dock === 'left' ? 'leftWidth' : dock === 'right' ? 'rightWidth' : 'bottomHeight';
  const horizontal = dock !== 'bottom', direction = dock === 'left' ? 1 : -1;
  const otherWidth = dock === 'left' && dockPanels(layout, 'right').length ? layout.rightWidth + 6 : dock === 'right' && dockPanels(layout, 'left').length ? layout.leftWidth + 6 : 0;
  const min = horizontal ? 240 : 150, max = Math.max(min, horizontal ? viewport.width - 326 - otherWidth : viewport.height - 166);
  const gesture = useRef<{ pointer: number; start: number; initial: number; target: HTMLElement } | null>(null);
  const latest = useRef(layout); latest.current = layout;
  const set = (value: number) => update({ ...latest.current, [key]: clamp(value, min, max) });
  const stop = (cancel = false) => {
    const drag = gesture.current; if (!drag) return;
    gesture.current = null;
    if (drag.target.hasPointerCapture(drag.pointer)) drag.target.releasePointerCapture(drag.pointer);
    if (cancel) set(drag.initial);
  };
  useEffect(() => {
    const escape = (event: globalThis.KeyboardEvent) => { if (event.key === 'Escape' && gesture.current) { event.preventDefault(); event.stopPropagation(); stop(true); } };
    document.addEventListener('keydown', escape, true);
    return () => document.removeEventListener('keydown', escape, true);
  });
  return <div className={`workspace-splitter workspace-splitter-${dock}`} role="separator" tabIndex={0} aria-label={`Redimensionar painel ${PLACEMENT_LABELS[dock].toLowerCase()}`} aria-orientation={horizontal ? 'vertical' : 'horizontal'} aria-valuemin={min} aria-valuemax={Math.floor(max)} aria-valuenow={Math.round(layout[key])} aria-valuetext={`${Math.round(layout[key])} pixels`} onPointerDown={event => {
    if (event.button !== 0) return;
    event.preventDefault(); event.currentTarget.focus(); event.currentTarget.setPointerCapture(event.pointerId);
    gesture.current = { pointer: event.pointerId, start: horizontal ? event.clientX : event.clientY, initial: layout[key], target: event.currentTarget };
  }} onPointerMove={event => {
    const drag = gesture.current;
    if (drag && drag.pointer === event.pointerId) set(drag.initial + ((horizontal ? event.clientX : event.clientY) - drag.start) * direction);
  }} onPointerUp={() => stop()} onPointerCancel={() => stop(true)} onLostPointerCapture={() => { if (gesture.current) stop(true); }} onKeyDown={event => {
    let value = layout[key], handled = true;
    const step = event.shiftKey ? 40 : 10;
    if (event.key === 'Home') value = min;
    else if (event.key === 'End') value = max;
    else if (horizontal && event.key === 'ArrowLeft') value -= direction * step;
    else if (horizontal && event.key === 'ArrowRight') value += direction * step;
    else if (!horizontal && event.key === 'ArrowUp') value += step;
    else if (!horizontal && event.key === 'ArrowDown') value -= step;
    else handled = false;
    if (handled) { event.preventDefault(); set(value); }
  }}><span /></div>;
}

export function Workspace({ layout, onChange, panels, children }: WorkspaceProps) {
  const root = useRef<HTMLDivElement>(null);
  const [viewport, setViewport] = useState<Viewport | null>(null);
  const [front, setFront] = useState<PanelId>('plan');
  const hosts = useMemo(() => Object.fromEntries(PANEL_IDS.map(id => { const host = document.createElement('div'); host.className = `workspace-panel-content workspace-content-${id}`; return [id, host]; })) as Record<PanelId, HTMLDivElement>, []);
  const safe = useMemo(() => viewport ? sanitizeLayout(layout, viewport) : layout, [layout, viewport]);
  const usableViewport = viewport ?? { width: window.innerWidth, height: window.innerHeight };
  const update = useCallback((next: LayoutState) => onChange(viewport ? sanitizeLayout(next, viewport) : next), [onChange, viewport]);
  const latest = useRef({ safe, update }); latest.current = { safe, update };
  const previous = useRef(layout);
  useLayoutEffect(() => {
    if (!root.current) return;
    const measure = ({ width, height }: { width: number; height: number }) => { if (width > 0 && height > 0) setViewport(old => old?.width === width && old?.height === height ? old : { width, height }); };
    measure(root.current.getBoundingClientRect());
    const observer = new ResizeObserver(entries => measure(entries[0].contentRect));
    observer.observe(root.current);
    return () => observer.disconnect();
  }, []);
  useEffect(() => { if (viewport && !same(safe, layout)) onChange(safe); }, [safe, layout, onChange, viewport]);
  useLayoutEffect(() => {
    const container = root.current;
    if (!container) return;
    const panelFor = (target: EventTarget | null) => {
      if (!(target instanceof Element)) return null;
      const element = target.closest<HTMLElement>('[data-panel]');
      const id = element?.dataset.panel as PanelId | undefined;
      return element && container.contains(element) && id && PANEL_IDS.includes(id) ? { element, id } : null;
    };
    const raise = (event: Event) => {
      const result = panelFor(event.target); if (!result) return;
      const panel = latest.current.safe.panels[result.id];
      if (panel.open && (panel.placement === 'float' || panel.maximized)) setFront(result.id);
    };
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || !(event.target instanceof Element)) return;
      // Controls and nested popovers own their Escape behavior. Portal contents are physical
      // descendants but React siblings, so window-level events deliberately use the DOM.
      if (event.target.closest('input,textarea,select,summary,[contenteditable="true"],[role="dialog"],.workspace-size-popover')) return;
      const result = panelFor(event.target); if (!result) return;
      // Let React handlers on nested controls consume Escape before the window closes.
      queueMicrotask(() => {
        if (event.defaultPrevented || !result.element.isConnected) return;
        const { safe: current, update: change } = latest.current;
        if (!current.panels[result.id].open) return;
        change(togglePanel(current, result.id));
        document.querySelector<HTMLButtonElement>('[data-workspace-menu]')?.focus();
      });
    };
    container.addEventListener('pointerdown', raise, true);
    container.addEventListener('focusin', raise, true);
    container.addEventListener('keydown', escape);
    return () => {
      container.removeEventListener('pointerdown', raise, true);
      container.removeEventListener('focusin', raise, true);
      container.removeEventListener('keydown', escape);
    };
  }, []);
  useEffect(() => {
    const last = previous.current;
    previous.current = safe;
    const request = safe.focusRequest;
    const requested = request && (request.id !== last.focusRequest?.id || request.sequence !== last.focusRequest?.sequence) ? request.id : null;
    const changed = PANEL_IDS.find(id => safe.panels[id].open && (!last.panels[id].open || safe.panels[id].maximized !== last.panels[id].maximized));
    const id = requested ?? changed;
    if (!id || !safe.panels[id].open) return;
    if (safe.panels[id].placement === 'float' || safe.panels[id].maximized) {
      setFront(id);
      if (!document.querySelector('[role="dialog"][aria-modal="true"]')) root.current?.querySelector<HTMLElement>(`[data-panel="${id}"] .workspace-panel-titlebar`)?.focus({ preventScroll: true });
    }
  }, [safe]);
  useEffect(() => () => { for (const host of Object.values(hosts)) host.remove(); }, [hosts]);
  const definitions = new Map(panels.map(panel => [panel.id, panel]));
  const left = dockPanels(safe, 'left'), right = dockPanels(safe, 'right'), bottom = dockPanels(safe, 'bottom');
  const columns = [left.length ? `${safe.leftWidth}px 6px` : '', 'minmax(0, 1fr)', right.length ? `6px ${safe.rightWidth}px` : ''].filter(Boolean).join(' ');
  const renderFrame = (id: PanelId, floating = false, visible = true) => <PanelFrame key={id} id={id} title={definitions.get(id)?.title ?? TITLES[id]} host={hosts[id]} layout={safe} update={update} viewport={usableViewport} floating={floating} visible={visible} zIndex={front === id ? 50 : safe.panels[id].maximized ? 40 : 30} />;
  const renderDock = (dock: Dock, ids: PanelId[]) => <div className={`workspace-dock workspace-dock-${dock}`} aria-label={`Painéis: ${PLACEMENT_LABELS[dock]}`}>
    {ids.length > 1 && <div className="workspace-dock-tabs" role="tablist" aria-label={`Abas: ${PLACEMENT_LABELS[dock]}`}>
      {ids.map((id, index) => <button key={id} id={`workspace-tab-${id}`} role="tab" aria-controls={`workspace-panel-${id}`} aria-selected={safe.active[dock] === id} tabIndex={safe.active[dock] === id ? 0 : -1} onClick={() => update({ ...safe, active: { ...safe.active, [dock]: id } })} onKeyDown={event => {
        let target: PanelId | undefined;
        if (event.key === 'ArrowRight') target = ids[(index + 1) % ids.length];
        else if (event.key === 'ArrowLeft') target = ids[(index - 1 + ids.length) % ids.length];
        else if (event.key === 'Home') target = ids[0];
        else if (event.key === 'End') target = ids[ids.length - 1];
        if (target) { event.preventDefault(); update({ ...safe, active: { ...safe.active, [dock]: target } }); document.getElementById(`workspace-tab-${target}`)?.focus(); }
      }}>{definitions.get(id)?.title ?? TITLES[id]}</button>)}
    </div>}
    {ids.map(id => renderFrame(id, false, safe.active[dock] === id))}
  </div>;
  return <div ref={root} className="workspace-shell" style={{ gridTemplateColumns: columns }}>
    {left.length > 0 && <>{renderDock('left', left)}<DockSplitter dock="left" layout={safe} update={update} viewport={usableViewport} /></>}
    <div className="workspace-center">
      <div className="workspace-main-view">{children}</div>
      {bottom.length > 0 && <><DockSplitter dock="bottom" layout={safe} update={update} viewport={usableViewport} /><div className="workspace-bottom-holder" style={{ height: safe.bottomHeight }}>{renderDock('bottom', bottom)}</div></>}
    </div>
    {right.length > 0 && <><DockSplitter dock="right" layout={safe} update={update} viewport={usableViewport} />{renderDock('right', right)}</>}
    {PANEL_IDS.filter(id => safe.panels[id].open && (safe.panels[id].placement === 'float' || safe.panels[id].maximized)).map(id => renderFrame(id, true))}
    {panels.map(panel => createPortal(panel.content, hosts[panel.id], panel.id))}
  </div>;
}

export function WorkspaceMenu({ layout, onChange }: { layout: LayoutState; onChange: (next: LayoutState) => void }) {
  const [open, setOpen] = useState(false), menu = useRef<HTMLDivElement>(null), trigger = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    const outside = (event: globalThis.PointerEvent) => { if (!menu.current?.contains(event.target as Node)) setOpen(false); };
    document.addEventListener('pointerdown', outside);
    return () => document.removeEventListener('pointerdown', outside);
  }, [open]);
  return <div className="workspace-menu" ref={menu} onKeyDown={event => { if (event.key === 'Escape') { event.stopPropagation(); setOpen(false); trigger.current?.focus(); } }}>
    <button ref={trigger} data-workspace-menu aria-expanded={open} aria-controls="workspace-layout-menu" onClick={() => setOpen(!open)} className="studio-tool" aria-label="Layout" data-tip="Organizar painéis"><PanelsTopLeft size={16} /></button>
    {open && <div className="workspace-menu-popover" id="workspace-layout-menu">
      <strong>Painéis do estúdio</strong>
      <p>Abra, feche ou mova cada painel pela sua barra de título.</p>
      {PANEL_IDS.map(id => <label className="workspace-menu-toggle" key={id}><input type="checkbox" checked={layout.panels[id].open} onChange={() => onChange(togglePanel(layout, id))} /><span>{TITLES[id]}</span><small>{PLACEMENT_LABELS[layout.panels[id].placement]}</small></label>)}
      <div className="workspace-menu-presets">
        <strong>Organização rápida</strong>
        <button onClick={() => { onChange(presetLayout('project')); setOpen(false); }}><PanelsTopLeft size={16} />Projeto · edição e mix</button>
        <button onClick={() => { onChange(presetLayout('notebook')); setOpen(false); }}><PanelRight size={16} />Notebook</button>
        <button onClick={() => { onChange(presetLayout('mixing')); setOpen(false); }}><Columns3 size={16} />Mixagem</button>
        <button onClick={() => { onChange(presetLayout('review')); setOpen(false); }}><Maximize2 size={16} />Revisar Mix Plan</button>
      </div>
      <button className="workspace-menu-reset" onClick={() => { onChange(defaultLayout()); setOpen(false); }}><RotateCcw size={15} />Restaurar layout padrão</button>
      <small>Layout salvo neste computador. Sua mix permanece intacta.</small>
    </div>}
  </div>;
}
