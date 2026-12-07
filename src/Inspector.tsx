import {StudioHint} from './StudioTools';
import { useState } from "react";
import { X, SlidersHorizontal } from "lucide-react";
import { Control, EqGraph } from "./components";
import { action } from "./api";
import { fmt, roles, type Track, type Processing, type Action } from "./types";
export default function Inspector({
  track,
  p,
  sr,
  tracks,
  reduction,
  busy,
  onClose,
  onActions,
  onRole,
  onMacro,
  macroValues,
  proposalId,
}: {
  track: Track;
  p: Processing;
  sr: number;
  tracks: Track[];
  reduction: number;
  busy: boolean;
  onClose: () => void;
  onActions: (a: Action[]) => void;
  onRole: (role: string) => void;
  onMacro: (name: string, value: number) => void;
  macroValues?: Record<string, number>;
  proposalId?: string;
}) {
  const [band, setBand] = useState(4);
  const [tab, setTab] = useState("Overview");
  const change = (processor: string, param: string, v: number) =>
    onActions([action(track.id, processor, param, v)]);
  const e = p.eq[band];
  return (
    <aside className="inspector">
      <div className="pane-title">
        <span>
          <SlidersHorizontal size={13} /> INSPECTOR
        </span>
        <button
          className="icon"
          onClick={onClose}
          aria-label="Fechar inspector"
        >
          <X size={14} />
        </button>
      </div>
      <h3>{track.name}</h3>
      <select
        aria-label="Papel da track"
        value={track.role}
        onChange={(e) => onRole(e.target.value)}
        disabled={busy}
      >
        {roles.map((r) => (
          <option key={r} value={r}>
            {r.replaceAll("_", " ")}
          </option>
        ))}
      </select>
      <div className="source-meta">
        {(track.sample_rate / 1000).toFixed(1)} kHz ·{" "}
        {track.channels === 1 ? "Mono" : "Stereo"} · {fmt(track.duration, 2)} s
      </div>
      <div className="inspector-tabs" role="tablist" aria-label="Inspector">
        {["Overview", "EQ", "Dynamics", "Saturation", "Space", "Analysis"].map(name => <button key={name} role="tab" aria-selected={tab === name} className={tab === name ? "selected" : ""} onClick={() => setTab(name)}>{name}</button>)}
      </div>
      {tab === "Overview" && <section className="inspector-overview">
        <Control label="Gain" value={p.gain} min={-60} max={12} unit="dB" disabled={busy} onCommit={v => change("gain", "gain", v)}/>
        <Control label="Pan" value={p.pan} min={-1} max={1} step={.01} disabled={busy} onCommit={v => change("pan", "pan", v)}/>
        <h4 tabIndex={0} data-tip="Solte o controle para aplicar. Ctrl+Z desfaz.">Macros</h4>
        {["prominence", "warmth", "punch", "depth", "width", "brightness", "aggression", "air"].map(name => <Control key={`${name}-${proposalId ?? "current"}`} label={name.toUpperCase()} value={macroValues?.[name] ?? .5} min={0} max={1} step={.01} disabled={busy} onCommit={v => onMacro(name, v)}/>)}
        <div className="source-chain">SOURCE → GAIN → EQ → COMP → SAT → PAN → SEND → BUS → MASTER</div>
      </section>}
      {tab === "EQ" && <details open>
        <summary>
          Parametric EQ <small>8 filters</small>
        </summary>
        <EqGraph
          bands={p.eq}
          sr={sr}
          selected={band}
          onSelect={setBand}
          onMove={(i, f, g) =>
            onActions([
              action(track.id, "eq", `${i}.frequency`, f),
              action(track.id, "eq", `${i}.gain`, g),
              action(track.id, "eq", `${i}.enabled`, 1),
            ])
          }
        />
        <div className="eq-scale">
          <span>20 Hz</span>
          <span>1 kHz</span>
          <span>20 kHz</span>
        </div>
        <div className="band-tabs">
          {["HP", "LP", "LS", "HS", "1", "2", "3", "4"].map((name, i) => (
            <button
              key={i}
              className={i === band ? "selected" : ""}
              onClick={() => setBand(i)}
            >
              {name}
              <i className={p.eq[i].enabled ? "on" : ""} />
            </button>
          ))}
        </div>
        <label className="check">
          <input
            type="checkbox"
            checked={e.enabled}
            disabled={busy}
            onChange={(e) =>
              change("eq", `${band}.enabled`, e.target.checked ? 1 : 0)
            }
          />{" "}
          Filtro ativo
        </label>
        <label className="numeric">
          Frequency{" "}
          <input
            aria-label="Frequência EQ"
            key={`${track.id}-${band}-${e.frequency}`}
            type="number"
            disabled={busy}
            min="20"
            max="20000"
            defaultValue={e.frequency}
            onBlur={(event) => {
              const v = +event.target.value;
              if (v !== e.frequency) change("eq", `${band}.frequency`, v);
            }}
          />
          <span>Hz</span>
        </label>
        <Control
          label="EQ gain"
          value={e.gain}
          min={-18}
          max={18}
          unit="dB"
          disabled={busy || band < 2}
          onCommit={(v) => change("eq", `${band}.gain`, v)}
        />
        <Control
          label="Q"
          value={e.q}
          min={0.1}
          max={12}
          step={0.01}
          disabled={busy}
          onCommit={(v) => change("eq", `${band}.q`, v)}
        />
      </details>}
      {tab === "Dynamics" && <details open>
        <summary>
          Compressor <small className="gr">GR {fmt(reduction)} dB</small>
        </summary>
        <label className="check">
          <input
            type="checkbox"
            checked={p.compressor.enabled}
            disabled={busy}
            onChange={(e) =>
              change("compressor", "enabled", e.target.checked ? 1 : 0)
            }
          />{" "}
          Ativo · stereo linked
        </label>
        {(
          [
            ["threshold", -60, 0, "dB"],
            ["ratio", 1, 20, ":1"],
            ["attack", 0.1, 200, "ms"],
            ["release", 10, 2000, "ms"],
            ["makeup", 0, 18, "dB"],
            ["mix", 0, 1, ""],
          ] as [keyof typeof p.compressor, number, number, string][]
        ).map(([key, min, max, unit]) => (
          <Control
            key={key}
            label={key}
            value={p.compressor[key] as number}
            min={min}
            max={max}
            unit={unit}
            step={key === "mix" ? 0.01 : 0.1}
            disabled={busy}
            onCommit={(v) => change("compressor", key, v)}
          />
        ))}
      </details>}
      {tab === "Saturation" && <details open>
        <summary>
          Saturation <small>Parallel waveshaper</small>
        </summary>
        <StudioHint label="Saturação da pista" text="Aplique drive moderado para adicionar harmônicos."/>
        {(
          [
            ["drive", 0, 24, "dB"],
            ["mix", 0, 1, ""],
            ["output", -24, 6, "dB"],
          ] as const
        ).map(([key, min, max, unit]) => (
          <Control
            key={key}
            label={key}
            value={p.saturation[key]}
            min={min}
            max={max}
            unit={unit}
            step={key === "mix" ? 0.01 : 0.1}
            disabled={busy}
            onCommit={(v) => change("saturation", key, v)}
          />
        ))}
      </details>}
      {tab === "Space" && <details open>
        <summary>Space & stereo</summary>
        <Control
          label="Reverb send"
          value={p.send}
          min={0}
          max={1}
          step={0.01}
          disabled={busy}
          onCommit={(v) => change("reverb", "send", v)}
        />
        <Control
          label="Width"
          value={p.width}
          min={0}
          max={2}
          step={0.01}
          disabled={busy || track.channels === 1}
          onCommit={(v) => change("pan", "width", v)}
        />
        {track.channels === 1 && (
          <p className="hint">
            Width só afeta stems estéreo. Para um par mono, use pan.
          </p>
        )}
      </details>}
      {tab === "Dynamics" && <details open>
        <summary>
          Sidechain <small>Pre-fader source</small>
        </summary>
        <select
          aria-label="Origem sidechain"
          value={p.sidechain.source ?? ""}
          disabled={busy}
          onChange={(e) =>
            onActions([
              action(
                track.id,
                "sidechain",
                "source",
                0,
                e.target.value || null,
              ),
            ])
          }
        >
          <option value="">Desligado</option>
          {tracks
            .filter((t) => t.id !== track.id)
            .map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
        </select>
        {(
          [
            ["threshold", -60, 0, "dB"],
            ["amount", 0, 18, "dB"],
            ["attack", 0.1, 100, "ms"],
            ["release", 10, 2000, "ms"],
          ] as const
        ).map(([key, min, max, unit]) => (
          <Control
            key={key}
            label={`SC ${key}`}
            value={p.sidechain[key]}
            min={min}
            max={max}
            unit={unit}
            disabled={busy}
            onCommit={(v) => change("sidechain", key, v)}
          />
        ))}
      </details>}
      {tab === "Analysis" && <details open>
        <summary>Source analysis</summary>
        <StudioHint label="Análise da pista" text="Os valores se referem ao áudio original da pista."/>
        <dl className="metrics">
          {Object.entries(track.metrics)
            .filter(([key]) => key !== "bands")
            .map(([k, v]) => (
              <div key={k}>
                <dt>{k.replaceAll("_", " ")}</dt>
                <dd>{fmt(v as number, k === "spectral_centroid" ? 0 : 2)}</dd>
              </div>
            ))}
        </dl>
        <small className="hint">
          Approx loudness: proxy de RMS, sem ponderação K ou gating LUFS.
        </small>
      </details>}
    </aside>
  );
}
