import { trackColor } from "./color-engine";
import { useId, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import {} from "./types";
import { BAND_COLORS, clamp, envelope, macroValue, pairKey, sourceSize, spectralPath, type MaskingPair, type VisualMixProps } from "./visual-mix";
import { MaskingDetails, MaskingList, VisualMixControls } from "./VisualMixControls";
import "./visual-mix.css";

type Drag = { id: string; x: number; y: number; startPan: number; startProminence: number; startDepth: number; pan: number; prominence: number; depth: number; axis: "pan" | "prominence" | "depth" | null; depthGesture: boolean };
const X = (pan: number) => 500 + pan * 390;
const Y = (prominence: number) => 458 - prominence * 360;

export default function MixCanvas(props: VisualMixProps) {
  const { project, status, selected, onSelect, onPan, onMacro, disabled, reducedMotion, masking = [] } = props;
  const svg = useRef<SVGSVGElement>(null);
  const dragRef = useRef<Drag | null>(null);
  const [draft, setDraft] = useState<Drag | null>(null);
  const [pair, setPair] = useState<MaskingPair | null>(null);
  const gradient = useId().replaceAll(":", "");
  const shapes = useMemo(() => new Map(project.tracks.map(t => [t.id, spectralPath(t, 96, 58)])), [project.tracks]);
  const point = (event: PointerEvent<SVGElement>) => {
    const matrix = svg.current?.getScreenCTM()?.inverse();
    return matrix ? new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix) : new DOMPoint(0, 0);
  };
  const start = (event: PointerEvent<SVGGElement>, id: string) => {
    onSelect(id);
    if (disabled || event.button !== 0) return;
    event.preventDefault();
    const p = point(event);
    const pan = project.mix.tracks[id].pan, prominence = macroValue(project, id, "prominence"), depth = macroValue(project, id, "depth");
    dragRef.current = { id, x: p.x, y: p.y, startPan: pan, startProminence: prominence, startDepth: depth, pan, prominence, depth, axis: null, depthGesture: event.shiftKey };
    event.currentTarget.setPointerCapture(event.pointerId);
  };
  const move = (event: PointerEvent<SVGGElement>) => {
    const d = dragRef.current;
    if (!d || disabled) return;
    const p = point(event), dx = p.x - d.x, dy = p.y - d.y;
    if (!d.axis && Math.hypot(dx, dy) < 5) return;
    d.axis ??= d.depthGesture ? "depth" : Math.abs(dx) > Math.abs(dy) ? "pan" : "prominence";
    if (d.axis === "pan") d.pan = clamp(d.startPan + dx / 390, -1, 1);
    if (d.axis === "prominence") d.prominence = clamp(d.startProminence - dy / 360);
    if (d.axis === "depth") d.depth = clamp(d.startDepth + dy / 360);
    setDraft({ ...d });
  };
  const end = (event: PointerEvent<SVGGElement>, cancel = false) => {
    const d = dragRef.current;
    dragRef.current = null;
    setDraft(null);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
    if (!d?.axis || disabled || cancel) return;
    if (d.axis === "pan" && Math.abs(d.pan - d.startPan) >= 0.005) onPan(d.id, d.pan);
    if (d.axis === "prominence" && Math.abs(d.prominence - d.startProminence) >= 0.005) onMacro(d.id, "prominence", d.prominence);
    if (d.axis === "depth" && Math.abs(d.depth - d.startDepth) >= 0.005) onMacro(d.id, "depth", d.depth);
  };
  const key = (event: KeyboardEvent<SVGGElement>, id: string) => {
    if (event.key === "Enter" || event.key === " ") { event.preventDefault(); onSelect(id); return; }
    if (disabled || event.repeat || !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) return;
    event.preventDefault(); onSelect(id);
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") onPan(id, clamp(project.mix.tracks[id].pan + (event.key === "ArrowLeft" ? -0.05 : 0.05), -1, 1));
    else if (event.shiftKey) onMacro(id, "depth", clamp(macroValue(project, id, "depth") + (event.key === "ArrowUp" ? -0.05 : 0.05)));
    else onMacro(id, "prominence", clamp(macroValue(project, id, "prominence") + (event.key === "ArrowUp" ? 0.05 : -0.05)));
  };
  const position = (id: string) => ({ x: X(draft?.id === id ? draft.pan : project.mix.tracks[id]?.pan ?? 0), y: Y(draft?.id === id ? draft.prominence : macroValue(project, id, "prominence")) });
  return <section className="visual-mix vm-canvas-view" aria-label="Mix Canvas">
    <header className="vm-header"><div><span className="vm-eyebrow">VISUAL MIXING</span><h2>MIX CANVAS</h2></div><p>Posicione intenções musicais.<br /><b>Um único estado de mix. DSP real.</b></p></header>
    <div className="vm-workspace">
      <div className="vm-stage-column">
        <div className="vm-stage vm-canvas-stage">
          <svg ref={svg} viewBox="0 0 1000 560" role="group" aria-label="Panorama horizontal, presença vertical; Shift e arraste vertical ajustam profundidade">
            <defs><linearGradient id={gradient}>{BAND_COLORS.map((c, i) => <stop key={c} offset={`${i / 7 * 100}%`} stopColor={c} />)}</linearGradient></defs>
            <rect x="62" y="62" width="876" height="432" rx="8" className="vm-field" />
            {[110, 305, 500, 695, 890].map(x => <line key={`x${x}`} x1={x} y1="68" x2={x} y2="488" className={x === 500 ? "vm-grid-center" : "vm-grid"} />)}
            {[98, 188, 278, 368, 458].map(y => <line key={`y${y}`} x1="68" y1={y} x2="932" y2={y} className="vm-grid" />)}
            <text x="500" y="33" textAnchor="middle" className="vm-axis-title">MAIS PRESENTE</text>
            <text x="500" y="525" textAnchor="middle" className="vm-axis-title">PANORAMA</text>
            <text x="104" y="525" className="vm-axis-label">100 L</text><text x="890" y="525" textAnchor="end" className="vm-axis-label">100 R</text>
            <text x="500" y="480" textAnchor="middle" className="vm-axis-label">MENOS PRESENTE</text>
            {masking.slice(0, 16).map(m => {
              if (!project.mix.tracks[m.a] || !project.mix.tracks[m.b]) return null;
              const a = position(m.a), b = position(m.b);
              return <g key={pairKey(m)} className="vm-mask-link" tabIndex={0} role="button" aria-label={`Possível masking entre ${project.tracks.find(t => t.id === m.a)?.name} e ${project.tracks.find(t => t.id === m.b)?.name}`} onClick={() => setPair(m)} onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setPair(m); } }}><line x1={a.x} y1={a.y} x2={b.x} y2={b.y} strokeWidth={3 + clamp(m.score) * 10} /><circle cx={(a.x + b.x) / 2} cy={(a.y + b.y) / 2} r="9" /><text x={(a.x + b.x) / 2} y={(a.y + b.y) / 2 + 4} textAnchor="middle">!</text></g>;
            })}
            {[...project.tracks].sort((a, b) => Number(a.id === selected) - Number(b.id === selected)).map(t => {
              const p = project.mix.tracks[t.id]; if (!p) return null;
              const pos = position(t.id), size = sourceSize(t, p.gain), depth = draft?.id === t.id ? draft.depth : macroValue(project, t.id, "depth");
              const activity = reducedMotion || !status.playing || status.dsp_load > 75 ? 0 : envelope(status.tracks[t.id]) * 0.22;
              const width = (0.75 + p.width * t.metrics.stereo_width * 0.55) * size;
              const color = trackColor(t);
              return <g key={t.id} transform={`translate(${pos.x},${pos.y})`} className={`vm-source ${selected === t.id ? "selected" : ""} ${p.mute ? "muted" : ""}`} tabIndex={0} role="button" aria-label={`${t.name}. Panorama ${Math.round(p.pan * 100)}, presença ${Math.round(macroValue(project, t.id, "prominence") * 100)}%. Use setas para editar.`} aria-pressed={selected === t.id} aria-disabled={disabled} onPointerDown={e => start(e, t.id)} onPointerMove={move} onPointerUp={e => end(e)} onPointerCancel={e => end(e, true)} onKeyDown={e => key(e, t.id)}>
                <ellipse rx={(63 + p.send * 45) * width} ry={(36 + p.send * 36) * size} className="vm-ambience" style={{ stroke: color, opacity: 0.12 + p.send * 0.6 }} />
                <path d={shapes.get(t.id)} transform={`scale(${width * (1 + activity)},${size * (1 + activity)})`} fill={`url(#${gradient})`} stroke={selected === t.id ? "#edfafe" : color} strokeWidth={selected === t.id ? 2.4 : 1.2} opacity={0.86 - depth * 0.23} />
                <line x1={-49 * width} x2={49 * width} y1="0" y2="0" className="vm-source-midline" />
                <text y={-43 * size - 5} textAnchor="middle" className="vm-source-name">{t.name.length > 25 ? `${t.name.slice(0, 24)}…` : t.name}</text>
                <text y={44 * size + 7} textAnchor="middle" className="vm-source-meta">{p.solo ? "SOLO · " : ""}{p.mute ? "MUTE · " : ""}{Math.round(depth * 100)}% depth</text>
              </g>;
            })}
          </svg>
          {draft?.axis ? <div className="vm-gesture" role="status">{draft.axis.toUpperCase()} · {Math.round((draft.axis === "pan" ? draft.pan : draft.axis === "depth" ? draft.depth : draft.prominence) * 100)}%<small>Solte para aplicar · Undo disponível.</small></div> : null}
          <MaskingDetails pair={pair} project={project} disabled={disabled} onMasking={props.onMasking} onClose={() => setPair(null)} />
        </div>
        <p className="vm-help">Arraste horizontalmente: pan · verticalmente: prominence · Shift + arraste vertical: depth. Um eixo por gesto. Setas também editam a fonte selecionada.</p>
        <MaskingList project={project} masking={masking} selectedPair={pair ? pairKey(pair) : null} onSelectPair={setPair} />
        <div className="vm-legend"><span>FORMA = energia por banda</span><span>HALO = reverb send</span><span>PULSO = meter real</span><span className="vm-frequency-gradient">GRAVES → AGUDOS</span></div>
      </div>
      <VisualMixControls {...props} />
    </div>
  </section>;
}
