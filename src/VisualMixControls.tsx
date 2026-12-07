import { trackColor } from "./color-engine";
import { useRef, useState } from "react";
import { fmt } from "./types";
import { clamp, hzLabel, MACROS, macroValue, pairKey, type MaskingPair, type VisualMixProps } from "./visual-mix";

export function CommitRange({ label, value, min = 0, max = 1, step = 0.01, disabled, onCommit, format = (n: number) => `${Math.round(n * 100)}%` }: {
  label: string; value: number; min?: number; max?: number; step?: number; disabled?: boolean;
  onCommit: (value: number) => void; format?: (value: number) => string;
}) {
  const [draft, setDraft] = useState<number | null>(null);
  const dirty = useRef(false);
  const finish = (n: number) => {
    if (!dirty.current) return;
    dirty.current = false;
    setDraft(null);
    if (Math.abs(n - value) > step / 2) onCommit(clamp(n, min, max));
  };
  return <label className="vm-range">
    <span>{label}<output>{format(draft ?? value)}</output></span>
    <input type="range" aria-label={label} min={min} max={max} step={step} value={draft ?? value} disabled={disabled}
      onChange={e => { dirty.current = true; setDraft(Number(e.target.value)); }}
      onPointerUp={e => finish(Number(e.currentTarget.value))}
      onKeyUp={e => { if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(e.key)) finish(Number(e.currentTarget.value)); }}
      onBlur={e => finish(Number(e.currentTarget.value))}
      onPointerCancel={() => { dirty.current = false; setDraft(null); }} />
  </label>;
}

export function VisualMixControls(props: VisualMixProps) {
  const { project, status, selected, onSelect, onPan, onMacro, onToggle, disabled } = props;
  const track = project.tracks.find(t => t.id === selected);
  const processing = track ? project.mix.tracks[track.id] : null;
  return <aside className="vm-inspector" aria-label="Controles da mix visual">
    <label className="vm-track-select">FONTE SELECIONADA
      <select aria-label="Selecionar fonte na mix visual" value={track?.id ?? ""} onChange={e => onSelect(e.target.value)}>
        <option value="" disabled>Selecione uma track</option>
        {project.tracks.map(t => <option key={t.id} value={t.id}>{t.name}</option>)}
      </select>
    </label>
    {track && processing ? <>
      <div className="vm-source-title"><i style={{ background: trackColor(track) }} /><div><b>{track.name}</b><small>{track.role.replaceAll("_", " ")}</small></div></div>
      <div className="vm-source-actions">
        <button type="button" disabled={disabled} aria-pressed={processing.mute} className={processing.mute ? "active" : ""} onClick={() => onToggle(track.id, "mute")}>Mute</button>
        <button type="button" disabled={disabled} aria-pressed={processing.solo} className={processing.solo ? "active" : ""} onClick={() => onToggle(track.id, "solo")}>Solo</button>
        <span className="vm-live-level">{fmt(status.tracks[track.id] ?? -120)} dBFS</span>
      </div>
      <CommitRange label="PANORAMA" min={-1} max={1} value={processing.pan} disabled={disabled} onCommit={n => onPan(track.id, n)} format={n => Math.abs(n) < 0.01 ? "C" : `${Math.round(Math.abs(n) * 100)}${n < 0 ? " L" : " R"}`} />
      <div className="vm-macros">
        {MACROS.map(m => <div title={m.help} key={m.name}><CommitRange label={m.label} value={macroValue(project, track.id, m.name)} disabled={disabled} onCommit={n => onMacro(track.id, m.name, n)} /></div>)}
      </div>
      <p className="vm-note">Solte o controle para aplicar um ajuste manual com Undo. DETAILS mostra o DSP aplicado. WIDTH indica a largura atual.</p>
      <details className="vm-details"><summary>DETAILS · DSP atual</summary>
        <dl><dt>Gain</dt><dd>{fmt(processing.gain)} dB</dd><dt>Pan / width</dt><dd>{fmt(processing.pan, 2)} / {fmt(processing.width, 2)}</dd><dt>Reverb send</dt><dd>{fmt(processing.send * 100, 0)}%</dd><dt>Compressor</dt><dd>{processing.compressor.enabled ? `${fmt(processing.compressor.threshold)} dB · ${fmt(processing.compressor.ratio)}:1` : "Bypass"}</dd><dt>Saturation</dt><dd>Drive {fmt(processing.saturation.drive)} · mix {fmt(processing.saturation.mix * 100, 0)}%</dd><dt>Redução de ganho</dt><dd>{fmt(status.reduction[track.id] ?? 0)} dB</dd></dl>
        <ul>{processing.eq.filter(b => b.enabled).map((b, i) => <li key={i}>{b.kind} · {hzLabel(b.frequency)} · {fmt(b.gain)} dB · Q {fmt(b.q, 2)}</li>)}</ul>
      </details>
    </> : <p className="vm-note">Clique em uma fonte para abrir os oito macros e seus parâmetros reais.</p>}
  </aside>;
}

export function MaskingDetails({ pair, project, disabled, onMasking, onClose }: Pick<VisualMixProps, "project" | "disabled" | "onMasking"> & { pair: MaskingPair | null; onClose: () => void }) {
  if (!pair) return null;
  const a = project.tracks.find(t => t.id === pair.a), b = project.tracks.find(t => t.id === pair.b);
  if (!a || !b) return null;
  return <section className="vm-masking-detail" aria-label="Possível sobreposição espectral">
    <div><strong>{a.name} × {b.name}</strong><button type="button" className="vm-close" onClick={onClose} aria-label="Fechar sobreposição">×</button></div>
    <p>Possível sobreposição · <b>{hzLabel(pair.region[0])}–{hzLabel(pair.region[1])}</b></p>
    <small>{pair.severity === "High" ? "Prioridade alta" : "Candidato"} · {pair.note || "Estimativa espectral dos arquivos de origem. Confirme ouvindo."}</small>
    {onMasking ? <div className="vm-masking-actions"><button type="button" disabled={disabled} onClick={() => onMasking("listen", pair)}>Ouvir par</button><button type="button" disabled={disabled} onClick={() => onMasking("preview", pair)}>Preview da solução</button><button type="button" disabled={disabled} onClick={() => { onMasking("ignore", pair); onClose(); }}>Ignorar</button></div> : null}
  </section>;
}

export function MaskingList({ project, masking = [], selectedPair, onSelectPair }: Pick<VisualMixProps, "project" | "masking"> & { selectedPair: string | null; onSelectPair: (pair: MaskingPair) => void }) {
  return <div className="vm-masking-list" aria-label="Candidatos a masking">
    <span>POSSÍVEL MASKING</span>
    {masking.length ? masking.slice(0, 12).map(pair => <button type="button" key={pairKey(pair)} aria-pressed={selectedPair === pairKey(pair)} onClick={() => onSelectPair(pair)}>{project.tracks.find(t => t.id === pair.a)?.name} × {project.tracks.find(t => t.id === pair.b)?.name}<small>{hzLabel(pair.region[0])}–{hzLabel(pair.region[1])}</small></button>) : <small>Nenhum candidato listado. A ausência de alerta não garante ausência de masking.</small>}
  </div>;
}
