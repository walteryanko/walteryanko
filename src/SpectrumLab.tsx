import {StudioHint} from './StudioTools';
import { trackColor } from "./color-engine";
import { useEffect, useMemo, useRef, useState } from "react";
import { AudioLines, Eye, EyeOff, Headphones, Pause, Play, RefreshCw, ScanLine, Sparkles, X } from "lucide-react";
import { api } from "./api";
import MixHealth from "./MixHealth";
import { clock, fmt, type Plan, type Project, type Status } from "./types";
import { maskingKey, maskingProposal, SPECTRAL_BANDS, spectrumPath, type MaskingCandidate } from "./spectrum-utils";
import "./spectrum-lab.css";

interface SpectrumSnapshot {
  sample_rate: number;
  position_seconds: number;
  post: boolean;
  window_seconds: number;
  frequencies_hz: number[];
  tracks: { track_id: string; magnitudes_db: number[]; peak_dbfs: number; rms_dbfs: number; correlation: number }[];
  note: string;
}
export interface SpectrumLabProps {
  project: Project;
  status: Status;
  selected: string | null;
  onSelect: (id: string) => void;
  onToggleSolo: (id: string) => void;
  onListenPair?: (ids: string[]) => void;
  onPlan?: (plan: Plan) => void;
  busy?: boolean;
  fps?: number;
  comparison?: string;
}
const hz = (value: number) => value >= 1000 ? `${(value / 1000).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} k` : `${Math.round(value)}`;
const RANGES = [{ name: "20 Hz — 20 kHz", min: 20, max: 20000 }, { name: "Graves · 20 — 350 Hz", min: 20, max: 350 }, { name: "Médios · 350 Hz — 5 kHz", min: 350, max: 5000 }, { name: "Agudos · 5 — 20 kHz", min: 5000, max: 20000 }];
const FREQUENCY_TICKS = [20, 40, 80, 160, 350, 1000, 2500, 5000, 10000, 20000];
const PLOT = { x: 52, y: 16, width: 800, height: 245 };

export default function SpectrumLab({ project, status, selected, onSelect, onToggleSolo, onListenPair, onPlan, busy = false, fps = 4, comparison = "current" }: SpectrumLabProps) {
  const [visible, setVisible] = useState<string[]>(() => project.tracks.slice(0, 4).map((track) => track.id));
  const [frozen, setFrozen] = useState(false);
  const [post, setPost] = useState(true);
  const [smoothing, setSmoothing] = useState(0.35);
  const [range, setRange] = useState(0);
  const [floor, setFloor] = useState(-96);
  const [snapshot, setSnapshot] = useState<SpectrumSnapshot | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [candidates, setCandidates] = useState<MaskingCandidate[]>([]);
  const [maskingError, setMaskingError] = useState("");
  const [ignored, setIgnored] = useState<string[]>([]);
  const [activeCandidate, setActiveCandidate] = useState<string | null>(null);
  const [refresh, setRefresh] = useState(0);
  const inFlight = useRef(false);
  const priorTrackCount = useRef(project.tracks.length);
  const latest = useRef({ status, project });
  useEffect(() => { latest.current = { status, project }; }, [status, project]);
  const trackKey = project.tracks.map((track) => track.id).join("|");
  const requestIds = useMemo(() => visible.filter((id) => project.tracks.some((track) => track.id === id)).slice(0, 8), [visible, trackKey]);
  const idsKey = requestIds.join("|");
  const mixRevision = useMemo(() => JSON.stringify([project.mix, project.automation]), [project.mix, project.automation]);
  const originalPostUnavailable = post && comparison === "master_original";

  useEffect(() => {
    if (originalPostUnavailable) {
      setSnapshot(null);
      setFrozen(false);
      setError("");
    }
  }, [originalPostUnavailable]);

  useEffect(() => {
    setSnapshot(null); setCandidates([]); setIgnored([]); setActiveCandidate(null); setFrozen(false); setError(""); setNotice("");
    setVisible(latest.current.project.tracks.slice(0, 4).map((track) => track.id));
  }, [project.id]);

  useEffect(() => {
    if (priorTrackCount.current === 0 && project.tracks.length > 0) {
      setVisible(project.tracks.slice(0, 4).map((track) => track.id));
    }
    priorTrackCount.current = project.tracks.length;
  }, [trackKey, project.tracks]);

  useEffect(() => {
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    let lastPosition = NaN;
    let lastRevision = "";
    const interval = 1000 / Math.max(1, Math.min(8, fps));
    if (frozen || busy || !requestIds.length || originalPostUnavailable) return;
    const poll = async () => {
      if (disposed) return;
      const { status: now } = latest.current;
      const position = Math.max(0, Number.isFinite(now.position) ? now.position : 0);
      // Analysis is secondary: reduce requests first when the audio callback is under pressure.
      const delay = now.dsp_load > 55 ? Math.max(interval, 1000) : interval;
      if (document.hidden || inFlight.current || (!now.playing && lastPosition === position && lastRevision === mixRevision)) {
        timer = setTimeout(poll, delay);
        return;
      }
      inFlight.current = true;
      try {
        const next = await api<SpectrumSnapshot>("spectrum", { track_ids: requestIds, position_seconds: position, post, smoothing });
        if (!disposed) {
          setSnapshot(next); setError(""); lastPosition = position; lastRevision = mixRevision;
        }
      } catch (cause) {
        if (!disposed) {
          setSnapshot(null);
          setError(cause instanceof Error ? cause.message : "Não foi possível calcular o espectro desta janela.");
        }
      } finally {
        inFlight.current = false;
        if (!disposed) timer = setTimeout(poll, delay);
      }
    };
    timer = setTimeout(poll, 0);
    return () => { disposed = true; clearTimeout(timer); };
  }, [project.id, idsKey, post, smoothing, frozen, busy, fps, mixRevision, refresh, comparison, originalPostUnavailable]);

  useEffect(() => {
    let disposed = false;
    setMaskingError("");
    if (busy || !project.tracks.length) return;
    const timer = setTimeout(() => {
      api<MaskingCandidate[]>("masking").then((result) => {
        if (!disposed) setCandidates(result);
      }).catch((cause) => {
        if (!disposed) setMaskingError(cause instanceof Error ? cause.message : "Não foi possível analisar as relações entre tracks.");
      });
    }, 150);
    return () => { disposed = true; clearTimeout(timer); };
  }, [project.id, project.modified, trackKey, busy, refresh]);

  const available = candidates.filter((candidate) => !ignored.includes(maskingKey(candidate)));
  const active = available.find((candidate) => maskingKey(candidate) === activeCandidate);
  const selectedRange = RANGES[range];
  const upper = Math.min(selectedRange.max, (snapshot?.sample_rate || project.sample_rate) / 2);
  const xForHz = (frequency: number) => PLOT.x + Math.log(frequency / selectedRange.min) / Math.log(upper / selectedRange.min) * PLOT.width;
  const toggleVisible = (id: string) => {
    setNotice("");
    if (visible.includes(id)) setVisible((ids) => ids.filter((current) => current !== id));
    else if (requestIds.length < 8) setVisible((ids) => [...ids, id]);
    else setNotice("Exiba até 8 tracks por vez para preservar o processamento de áudio.");
  };
  const selectCandidate = (candidate: MaskingCandidate) => {
    setActiveCandidate(maskingKey(candidate));
    setVisible([candidate.a, candidate.b]);
    setFrozen(false);
  };
  const prepareCandidate = (candidate: MaskingCandidate) => {
    try {
      const plan = maskingProposal(project, candidate);
      onPlan?.(plan);
      setNotice("Proposta enviada ao AI Mix Engineer. Use Preview e compare antes de aplicar.");
    } catch (cause) {
      setNotice(cause instanceof Error ? cause.message : "Não foi possível preparar esta proposta.");
    }
  };

  return <div className="spectrum-lab">
    <header className="spectrum-header">
      <div><span className="spectrum-kicker"><ScanLine size={14} /> SPECTRUM LAB</span><h2>Ouça as relações. Veja o espaço.</h2><StudioHint label="Análise espectral" text="Mostra o espectro na posição do cursor e aceita até oito curvas."/></div>
      <span className={`spectrum-live ${frozen ? "is-frozen" : ""}`}><i />{frozen ? "CONGELADO" : status.dsp_load > 55 ? "VISUALIZAÇÃO REDUZIDA · 1 FPS" : status.playing ? "ACOMPANHANDO" : "JANELA NA POSIÇÃO"}</span>
    </header>
    <div className="spectrum-toolbar">
      <div className="spectrum-signal" aria-label="Ponto de análise"><button className={!post ? "active" : ""} disabled={frozen || busy} aria-pressed={!post} onClick={() => { setSnapshot(null); setPost(false); }}>PRE DSP</button><button className={post ? "active" : ""} disabled={frozen || busy} aria-pressed={post} onClick={() => { setSnapshot(null); setPost(true); }}>POST DSP</button></div>
      <label>Frequência<select aria-label="Faixa de frequência" value={range} onChange={(event) => setRange(+event.target.value)}>{RANGES.map((option, index) => <option value={index} key={option.name}>{option.name}</option>)}</select></label>
      <label>Escala<select aria-label="Escala em decibéis" value={floor} onChange={(event) => setFloor(+event.target.value)}><option value={-72}>72 dB</option><option value={-96}>96 dB</option><option value={-120}>120 dB</option></select></label>
      <label>Suavização<select aria-label="Suavização espectral" value={smoothing} disabled={frozen || busy} onChange={(event) => setSmoothing(+event.target.value)}><option value={0}>Nenhuma</option><option value={0.35}>Leve</option><option value={0.75}>Alta</option></select></label>
      <button className={frozen ? "active" : ""} aria-pressed={frozen} onClick={() => setFrozen((value) => !value)} disabled={!snapshot && !frozen}>{frozen ? <Play size={13} /> : <Pause size={13} />}{frozen ? "Retomar" : "Freeze"}</button>
    </div>

    <div className="spectrum-chart" aria-label="Espectro por frequência do áudio local">
      <svg viewBox="0 0 880 302" role="img" aria-labelledby="spectrum-chart-title spectrum-chart-description">
        <title id="spectrum-chart-title">Sobreposição de espectros {snapshot?.post ? "após" : "antes do"} DSP</title>
        <desc id="spectrum-chart-description">Eixo horizontal logarítmico em hertz. Eixo vertical magnitude em decibéis relativa à escala digital. As linhas são calculadas do áudio, na janela indicada.</desc>
        <defs><clipPath id="spectrum-plot-clip"><rect x={PLOT.x} y={PLOT.y} width={PLOT.width} height={PLOT.height} /></clipPath></defs>
        {[0, -24, -48, -72, -96, -120].filter((db) => db >= floor).map((db) => <g key={db}><line className="spectrum-grid" x1={PLOT.x} x2={PLOT.x + PLOT.width} y1={PLOT.y + db / floor * PLOT.height} y2={PLOT.y + db / floor * PLOT.height} /><text className="spectrum-axis" textAnchor="end" x={PLOT.x - 10} y={PLOT.y + db / floor * PLOT.height + 4}>{db}</text></g>)}
        {FREQUENCY_TICKS.filter((frequency) => frequency >= selectedRange.min && frequency <= upper).map((frequency) => <g key={frequency}><line className="spectrum-grid" x1={xForHz(frequency)} x2={xForHz(frequency)} y1={PLOT.y} y2={PLOT.y + PLOT.height} /><text className="spectrum-axis" textAnchor="middle" x={xForHz(frequency)} y={PLOT.y + PLOT.height + 20}>{hz(frequency)}</text></g>)}
        <text className="spectrum-axis" x="9" y="290">dB</text><text className="spectrum-axis" x="851" y="296">Hz</text>
        <g clipPath="url(#spectrum-plot-clip)">
          {active && <rect className="spectrum-mask-region" x={xForHz(Math.max(active.region[0], selectedRange.min))} y={PLOT.y} width={Math.max(0, xForHz(Math.min(active.region[1], upper)) - xForHz(Math.max(active.region[0], selectedRange.min)))} height={PLOT.height} />}
          {!originalPostUnavailable && snapshot?.tracks.filter((trace) => requestIds.includes(trace.track_id)).map((trace) => {
            const track = project.tracks.find((item) => item.id === trace.track_id);
            return <path key={trace.track_id} transform={`translate(${PLOT.x} ${PLOT.y})`} d={spectrumPath(snapshot.frequencies_hz, trace.magnitudes_db, selectedRange.min, upper, floor, PLOT.width, PLOT.height)} fill="none" stroke={trackColor(track)} strokeWidth={selected === trace.track_id ? 2.5 : 1.7} opacity={selected && selected !== trace.track_id ? 0.67 : 1} vectorEffect="non-scaling-stroke"><title>{track?.name || "Track"}</title></path>;
          })}
        </g>
      </svg>
      {(!snapshot || !requestIds.length || originalPostUnavailable) && <div className="spectrum-chart-empty"><AudioLines size={28} /><strong>{originalPostUnavailable ? "POST indisponível no master original" : !requestIds.length ? "Selecione as tracks para comparar" : busy ? "Áudio ocupado com outra tarefa" : error ? "Espectro indisponível nesta janela" : "Calculando a janela de áudio…"}</strong><span>{originalPostUnavailable ? "Escolha PRE para analisar as fontes ou Current Mix para analisar o DSP." : "As curvas aparecem somente após o cálculo real da FFT."}</span></div>}
      <div className="spectrum-window"><span>{snapshot ? `${clock(snapshot.position_seconds)} · ${fmt(snapshot.window_seconds * 1000, 0)} ms · ${fmt(snapshot.sample_rate / 1000, 1)} kHz` : "Sem janela calculada"}</span><span>{snapshot?.post ? "Track após DSP · antes dos buses" : "Arquivo de origem · antes do DSP"}</span></div>
    </div>
    {error && <p className="spectrum-error" role="status">{error}<button onClick={() => setRefresh((value) => value + 1)} disabled={busy}><RefreshCw size={12} /> Tentar novamente</button></p>}
    {originalPostUnavailable && <p className="spectrum-notice">A/B: você está ouvindo o master original, um arquivo estéreo separado. POST por track não está disponível nessa comparação. Escolha PRE ou volte para Current Mix.</p>}
    <p className="spectrum-note">{snapshot?.note || "POST DSP usa o mesmo processador determinístico da reprodução em uma janela curta, antes dos buses, master e reverb compartilhado. A FFT não representa o estado completo das caudas de efeitos."}</p>

    <div className="spectrum-tracks" aria-label="Tracks visíveis no espectro">
      {project.tracks.map((track) => {
        const shown = requestIds.includes(track.id);
        const trace = snapshot?.tracks.find((item) => item.track_id === track.id);
        const solo = project.mix.tracks[track.id]?.solo || false;
        return <div className={`spectrum-track ${shown ? "shown" : ""} ${selected === track.id ? "is-selected" : ""}`} key={track.id}>
          <button className="spectrum-visibility" onClick={() => toggleVisible(track.id)} aria-label={`${shown ? "Ocultar" : "Exibir"} ${track.name} no espectro`} aria-pressed={shown} style={{ color: trackColor(track) }}>{shown ? <Eye size={14} /> : <EyeOff size={14} />}</button>
          <button className="spectrum-track-select" onClick={() => onSelect(track.id)}><i style={{ background: trackColor(track) }} /><span>{track.name}<small>{shown && trace ? `Pico ${fmt(trace.peak_dbfs)} · RMS ${fmt(trace.rms_dbfs)} dBFS` : track.role.replaceAll("_", " ")}</small></span></button>
          <button className={`spectrum-solo ${solo ? "active" : ""}`} aria-label={`Solo de ${track.name}`} aria-pressed={solo} disabled={busy} onClick={() => onToggleSolo(track.id)}>S</button>
        </div>;
      })}
    </div>
    {notice && <p className="spectrum-notice" role="status">{notice}<button className="icon" aria-label="Fechar aviso" onClick={() => setNotice("")}><X size={12} /></button></p>}

    <section className="masking-lab" aria-labelledby="masking-title">
      <div className="spectrum-section-heading"><div><span className="spectrum-kicker">MASKING MAP · STEMS DE ORIGEM</span><h3 id="masking-title">Possíveis disputas por espaço</h3></div><span className="masking-count">{available.length} {available.length === 1 ? "candidato" : "candidatos"}</span></div>
      <StudioHint label="Sobreposição de frequências" text="Compare as pistas na mesma faixa e ouça o par para avaliar o mascaramento."/>
      {maskingError && <p className="spectrum-error" role="status">{maskingError}</p>}
      {available.length > 0 ? <div className="masking-table-scroll"><table className="masking-map"><thead><tr><th>Relação</th>{SPECTRAL_BANDS.slice(0, -1).map((low, index) => <th key={low}>{hz(low)}–{hz(SPECTRAL_BANDS[index + 1])}<small>Hz</small></th>)}</tr></thead><tbody>{available.map((candidate) => {
        const a = project.tracks.find((track) => track.id === candidate.a), b = project.tracks.find((track) => track.id === candidate.b);
        if (!a || !b) return null;
        return <tr key={maskingKey(candidate)} className={activeCandidate === maskingKey(candidate) ? "is-selected" : ""}><th><button onClick={() => selectCandidate(candidate)}>{a.name}<span>× {b.name}</span></button></th>{SPECTRAL_BANDS.slice(0, -1).map((low, index) => {
          const present = candidate.region[0] < SPECTRAL_BANDS[index + 1] && candidate.region[1] > low;
          return <td key={low}>{present ? <button className={`masking-cell ${candidate.severity === "High" ? "high" : "medium"}`} style={{ opacity: 0.45 + Math.min(1, Math.max(0, candidate.score) * 3) * 0.55 }} aria-label={`Possível sobreposição entre ${a.name} e ${b.name}, ${hz(low)} a ${hz(SPECTRAL_BANDS[index + 1])} Hz, ${candidate.severity === "High" ? "alta" : "moderada"}`} onClick={() => selectCandidate(candidate)}>{candidate.severity === "High" ? "ALTA" : "MÉDIA"}</button> : <span className="masking-empty-cell" />}</td>;
        })}</tr>;
      })}</tbody></table></div> : !maskingError && <p className="masking-empty">Nenhum candidato ativo para os pares analisados. Isso não garante ausência de conflitos na mix.</p>}
      {active && <div className="masking-detail"><div><strong>{project.tracks.find((track) => track.id === active.a)?.name} × {project.tracks.find((track) => track.id === active.b)?.name}</strong><span>{hz(active.region[0])}–{hz(active.region[1])} Hz · hipótese {active.severity === "High" ? "forte" : "moderada"}</span><p>{active.note}</p></div><div className="masking-actions"><button disabled={busy || !onListenPair} onClick={() => onListenPair?.([active.a, active.b])} title="Alterna escuta do par e mix completa"><Headphones size={13} /> Ouvir par / mix</button><button disabled={busy || !onPlan} onClick={() => prepareCandidate(active)}><Sparkles size={13} /> Propor correção</button><button onClick={() => { setIgnored((items) => [...items, maskingKey(active)]); setActiveCandidate(null); }}>Ignorar</button></div></div>}
      {ignored.length > 0 && <button className="text-button" onClick={() => setIgnored([])}>Mostrar {ignored.length} {ignored.length === 1 ? "candidato ignorado" : "candidatos ignorados"}</button>}
    </section>
    <MixHealth project={project} busy={busy} />
  </div>;
}
