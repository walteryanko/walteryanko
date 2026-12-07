import {StudioHint} from './StudioTools';
import { useEffect, useState } from 'react';
import type { Session, Status } from './types';
import './console.css';

export type ConsolePoint = { time: number; value: number };
export type ConsoleLane = { parameter: string; enabled: boolean; points: ConsolePoint[] };
export type ConsoleSend = { target: string; level_db: number; pre_fader: boolean; enabled: boolean };
export type ConsoleChannel = { trim_db: number; phase_invert: boolean; fader_db: number; output: string | null; sends: ConsoleSend[]; read: boolean; lanes: ConsoleLane[] };
export type ConsoleBus = { name: string; gain_db: number; pan: number; mute: boolean; output: string; sends: ConsoleSend[]; read: boolean; lanes: ConsoleLane[] };
export type ConsoleState = { schema: number; channels: Record<string, ConsoleChannel>; buses: Record<string, ConsoleBus> };
export const emptyConsole = (): ConsoleState => ({ schema: 1, channels: {}, buses: {} });
const emptyChannel = (): ConsoleChannel => ({ trim_db: 0, phase_invert: false, fader_db: 0, output: null, sends: [], read: true, lanes: [] });
const fixedBuses = ['drum_bus', 'vocal_bus', 'music_bus', 'fx_bus'];
type Props = { session: Session; status: Status; busy: boolean; selectedTrack?:string|null; onSelect?:(id:string)=>void; onCall: (op: string, data?: unknown) => Promise<Session | null | undefined> };

export default function ConsolePanel({ session, status, busy, onCall, selectedTrack, onSelect }: Props) {
  const current = session.project.mix.console;
  const currentKey = JSON.stringify(current ?? emptyConsole());
  const [draft, setDraft] = useState<ConsoleState>(() => structuredClone(current ?? emptyConsole()));
  const [selected, setSelected] = useState(session.project.tracks[0]?.id ?? '');
  useEffect(()=>{if(selectedTrack){setSelected(selectedTrack);setParameter('fader_db');setPointIndex(null);}},[selectedTrack,session.project.id]);
  const [parameter, setParameter] = useState('fader_db');
  const [pointIndex, setPointIndex] = useState<number | null>(null);
  const [message, setMessage] = useState('');
  useEffect(() => { setDraft(JSON.parse(currentKey) as ConsoleState); setMessage(''); }, [currentKey, session.project.id]);
  const isBus = selected.startsWith('bus:');
  const strip = isBus ? draft.buses[selected] : draft.channels[selected] ?? emptyChannel();
  const selectedExists = isBus ? !!draft.buses[selected] : session.project.tracks.some(t => t.id === selected);
  const dirty = JSON.stringify(draft) !== JSON.stringify(current ?? emptyConsole());
  const destinations = ['master', ...fixedBuses, ...Object.keys(draft.buses)];
  const maxTime = Math.max(1, ...session.project.tracks.map(t => t.duration), ...(strip?.lanes.flatMap(l => l.points.map(p => p.time)) ?? []));
  const lane = strip?.lanes.find(l => l.parameter === parameter);
  const points = lane?.points ?? [];
  const min = parameter === 'pan' ? -1 : -120;
  const max = parameter === 'pan' ? 1 : 12;
  function edit(values: Partial<Omit<ConsoleChannel, 'output'> & Omit<ConsoleBus, 'output'>> & { output?: string | null }) {
    if (!selectedExists) return;
    setDraft(d => isBus
      ? { ...d, buses: { ...d.buses, [selected]: { ...d.buses[selected], ...values, output: values.output ?? d.buses[selected].output } } }
      : { ...d, channels: { ...d.channels, [selected]: { ...(d.channels[selected] ?? emptyChannel()), ...values } } });
  }
  function editLane(next: ConsolePoint[], enabled = lane?.enabled ?? true) {
    if (!strip) return;
    edit({ lanes: [...strip.lanes.filter(l => l.parameter !== parameter), { parameter, enabled, points: next }] });
  }
  function editPoint(index: number, values: Partial<ConsolePoint>) {
    editLane(points.map((p, i) => i === index ? { ...p, ...values } : p));
  }
  function addPoint(time: number, value: number) {
    const t = Math.round(Math.max(0, Math.min(1800, time)) * 10000) / 10000;
    const next = [...points.filter(p => p.time !== t), { time: t, value: Math.max(min, Math.min(max, value)) }].sort((a, b) => a.time - b.time);
    editLane(next); setPointIndex(next.findIndex(p => p.time === t));
  }
  async function apply() {
    const next = structuredClone(draft);
    for (const s of [...Object.values(next.channels), ...Object.values(next.buses)]) {
      for (const l of s.lanes) l.points.sort((a, b) => a.time - b.time);
    }
    setMessage('');
    try {
      const result = await onCall('console_update', { console: next, expected: current ?? emptyConsole() });
      setMessage(result ? 'Console aplicado e salvo. Undo/redo disponível.' : 'Não aplicado. Revise a mensagem da sessão.');
    } catch (e) { setMessage(String(e)); }
  }
  function newBus() {
    const id = `bus:${crypto.randomUUID()}`;
    setDraft(d => ({ ...d, buses: { ...d.buses, [id]: { name: `Bus ${Object.keys(d.buses).length + 1}`, gain_db: 0, pan: 0, mute: false, output: 'master', sends: [], read: true, lanes: [] } } }));
    setSelected(id); setParameter('fader_db'); setPointIndex(null);
  }
  return <details className="console-panel">
    <summary>Routing & automação <span>{Object.keys(draft.buses).length} buses adicionais · {dirty ? 'edição pendente' : 'salvo'}</span></summary>
    <div className="console-toolbar">
      <label>Canal<select aria-label="Canal do console" value={selectedExists ? selected : ''} onChange={e => { setSelected(e.target.value); if(!e.target.value.startsWith('bus:'))onSelect?.(e.target.value); setParameter('fader_db'); setPointIndex(null); }}>
        {!selectedExists && <option value="">Selecione um canal</option>}
        <optgroup label="Tracks">{session.project.tracks.map(t => <option key={t.id} value={t.id}>{t.name}</option>)}</optgroup>
        <optgroup label="Buses">{Object.entries(draft.buses).map(([id, b]) => <option key={id} value={id}>{b.name}</option>)}</optgroup>
      </select></label>
      <button disabled={busy || Object.keys(draft.buses).length >= 32} onClick={newBus}>+ Bus</button>
      <button disabled={busy || !dirty} onClick={() => void apply()}>Aplicar console</button>
      <button disabled={busy || !dirty} onClick={() => setDraft(structuredClone(current ?? emptyConsole()))}>Reverter edição</button>
    </div>
    {selectedExists && strip && <fieldset disabled={busy}>
      <div className="console-fields">
        {isBus ? <label>Nome<input aria-label="Nome do bus" value={draft.buses[selected].name} maxLength={120} onChange={e => edit({ name: e.target.value })}/></label> : <>
          <label>Trim dB<input aria-label="Trim dB" type="number" min={-60} max={24} step={0.1} value={(strip as ConsoleChannel).trim_db} onChange={e => edit({ trim_db: +e.target.value })}/></label>
          <label><input type="checkbox" checked={(strip as ConsoleChannel).phase_invert} onChange={e => edit({ phase_invert: e.target.checked })}/>Inverter fase</label>
        </>}
        <label>Fader dB<input aria-label="Fader dB" type="number" min={-120} max={12} step={0.1} value={isBus ? (strip as ConsoleBus).gain_db : (strip as ConsoleChannel).fader_db} onChange={e => edit(isBus ? { gain_db: +e.target.value } : { fader_db: +e.target.value })}/></label>
        {isBus && <>
          <label>Pan<input aria-label="Pan do bus" type="number" min={-1} max={1} step={0.01} value={draft.buses[selected].pan} onChange={e => edit({ pan: +e.target.value })}/></label>
          <label><input type="checkbox" checked={draft.buses[selected].mute} onChange={e => edit({ mute: e.target.checked })}/>Mute bus</label>
        </>}
        <label>Saída<select aria-label="Saída do console" value={strip.output ?? ''} onChange={e => edit({ output: e.target.value || null })}>
          {!isBus && <option value="">Bus por função da track</option>}
          {destinations.filter(id => id !== selected).map(id => <option key={id} value={id}>{draft.buses[id]?.name ?? id}</option>)}
        </select></label>
        <label>Automação<select aria-label="Modo de automação" value={strip.read ? 'read' : 'bypass'} onChange={e => edit({ read: e.target.value === 'read' })}><option value="read">Read</option><option value="bypass">Bypass</option></select></label>
        <output aria-label="Pico do canal">Pico: {(status.tracks[selected] ?? -120).toFixed(1)} dBFS</output>
      </div>
      <div className="console-sends">
        <strong>Sends</strong>
        {strip.sends.map((send, i) => <div className="console-send" key={i}>
          <label><input aria-label={`Send ${i + 1} ativo`} type="checkbox" checked={send.enabled} onChange={e => edit({ sends: strip.sends.map((s, n) => n === i ? { ...s, enabled: e.target.checked } : s) })}/>{i + 1}</label>
          <select aria-label={`Destino send ${i + 1}`} value={send.target} onChange={e => edit({ sends: strip.sends.map((s, n) => n === i ? { ...s, target: e.target.value } : s) })}>{destinations.filter(id => id !== selected).map(id => <option key={id} value={id}>{draft.buses[id]?.name ?? id}</option>)}</select>
          <label>dB<input aria-label={`Nível send ${i + 1}`} type="number" min={-120} max={12} step={0.1} value={send.level_db} onChange={e => edit({ sends: strip.sends.map((s, n) => n === i ? { ...s, level_db: +e.target.value } : s) })}/></label>
          <select aria-label={`Posição send ${i + 1}`} value={send.pre_fader ? 'pre' : 'post'} onChange={e => edit({ sends: strip.sends.map((s, n) => n === i ? { ...s, pre_fader: e.target.value === 'pre' } : s) })}><option value="pre">Pré-fader / pré-pan</option><option value="post">Pós-fader / pós-pan</option></select>
          <button onClick={() => { edit({ sends: strip.sends.filter((_, n) => n !== i), lanes: strip.lanes.flatMap(l => { if (!l.parameter.startsWith('send:')) return [l]; const n = +l.parameter.slice(5); return n === i ? [] : [{ ...l, parameter: `send:${n > i ? n - 1 : n}` }]; }) }); setParameter('fader_db'); }}>Remover</button>
        </div>)}
        <button disabled={strip.sends.length >= 8} onClick={() => edit({ sends: [...strip.sends, { target: 'fx_bus', level_db: -12, pre_fader: false, enabled: true }] })}>+ Send</button>
      </div>
      <div className="console-automation">
        <div className="console-toolbar"><label>Curva<select aria-label="Parâmetro da curva" value={parameter} onChange={e => { setParameter(e.target.value); setPointIndex(null); }}><option value="fader_db">Volume · dB</option><option value="pan">Pan</option>{strip.sends.map((_, i) => <option key={i} value={`send:${i}`}>Send {i + 1} · dB</option>)}</select></label>
          <button onClick={() => addPoint(status.position, 0)}>+ Ponto no cursor</button>
          <label><input type="checkbox" checked={lane?.enabled ?? true} onChange={e => editLane(points, e.target.checked)}/>Curva ativa</label>
        </div>
        <svg viewBox="0 0 600 140" preserveAspectRatio="none" role="img" aria-label={`Curva ${parameter}; clique para adicionar ponto`} onClick={e => {
          const r = e.currentTarget.getBoundingClientRect();
          addPoint((e.clientX - r.left) / r.width * maxTime, max - (e.clientY - r.top) / r.height * (max - min));
        }}>
          <path d="M0 70H600 M0 139H600" stroke="#34434b"/>
          <polyline points={points.map(p => `${p.time / maxTime * 600},${(max - p.value) / (max - min) * 140}`).join(' ')} fill="none" stroke="#63e6c5" strokeWidth="2"/>
          <line x1={status.position / maxTime * 600} x2={status.position / maxTime * 600} y1="0" y2="140" stroke="#f6c16c"/>
          {points.map((p, i) => <circle key={i} cx={p.time / maxTime * 600} cy={(max - p.value) / (max - min) * 140} r={pointIndex === i ? 6 : 4} fill={pointIndex === i ? '#fff' : '#63e6c5'} onClick={e => { e.stopPropagation(); setPointIndex(i); }}/>)}</svg>
        <small>0–{maxTime.toFixed(2)} s · {min}…{max} {parameter === 'pan' ? '' : 'dB'} · selecione um ponto para mover pelo tempo/valor.</small>
        <div className="console-points">{points.map((point, i) => <div key={i} className={pointIndex === i ? 'selected' : ''}>
          <button aria-label={`Selecionar ponto ${i + 1}`} onClick={() => setPointIndex(i)}>{i + 1}</button>
          <label>Tempo (s)<input aria-label={`Tempo ponto ${i + 1}`} type="number" min={0} max={1800} step={0.01} value={point.time} onChange={e => editPoint(i, { time: +e.target.value })}/></label>
          <label>Valor<input aria-label={`Valor ponto ${i + 1}`} type="number" min={min} max={max} step={0.01} value={point.value} onChange={e => editPoint(i, { value: +e.target.value })}/></label>
          <button aria-label={`Remover ponto ${i + 1}`} onClick={() => editLane(points.filter((_, n) => n !== i))}>×</button>
        </div>)}</div>
      </div>
    </fieldset>}
    {message ? <p role="status">{message}</p> : <StudioHint label="Aplicar console" text="Aplique o console para ouvir o ajuste. Os efeitos da pista ficam no inspector."/>}
  </details>;
}
