import {StudioHint} from './StudioTools';
import { useEffect, useMemo, useState } from "react";
import { Check, Code2, Headphones, Search, Sparkles, X } from "lucide-react";
import type { Action, Session, Track } from "./types";
import { clock, fmt } from "./types";
import "./mix-plan-panel.css";

export interface MixPlanPanelProps {
  proposal: Session["proposal"];
  tracks: Track[];
  busy: boolean;
  comparison: string;
  onPreview: () => void;
  onApply: () => void;
  onReject: () => void;
  onEdit: () => void;
}

const processors: Record<string, string> = {
  gain: "Nível", pan: "Panorama", eq: "Equalizador", compressor: "Compressor",
  saturation: "Saturação", reverb: "Reverb", sidechain: "Sidechain",
  master: "Master", bus: "Bus", macro: "Macro musical",
};
const parameters: Record<string, string> = {
  gain: "Ganho", pan: "Panorama", width: "Largura estéreo", mute: "Mute",
  solo: "Solo", send: "Envio", enabled: "Ativo", threshold: "Threshold",
  ratio: "Ratio", attack: "Attack", release: "Release", makeup: "Makeup",
  mix: "Mix", drive: "Drive", output: "Saída", amount: "Redução máxima",
  source: "Fonte", frequency: "Frequência", q: "Q", decay: "Decay",
  predelay: "Pre-delay", damping: "Damping", wet: "Wet",
};
const normalize = (text: string) => text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLocaleLowerCase("pt-BR");

function parameterLabel(action: Action) {
  if (action.processor === "eq" && /^\d+\.(frequency|gain|q|enabled)$/.test(action.parameter)) {
    const [band, parameter] = action.parameter.split(".");
    return `Banda ${Number(band) + 1} · ${parameters[parameter]}`;
  }
  return parameters[action.parameter] || action.parameter;
}

function valueLabel(action: Action) {
  const parameter = action.processor === "eq" ? action.parameter.split(".")[1] : action.parameter;
  const numeric = String(action.value);
  const prefix = action.operation === "delta" ? (action.value >= 0 ? "+" : "") : action.operation === "set" ? "→ " : `${action.operation} `;
  // Unit mapping follows the native validator. Unknown parameters keep their raw value.
  let unit = "";
  if ((action.processor === "eq" && parameter === "gain") ||
    ["gain.gain", "master.gain", "bus.gain", "compressor.threshold", "compressor.makeup",
      "saturation.drive", "saturation.output", "sidechain.threshold", "sidechain.amount"].includes(`${action.processor}.${parameter}`)) unit = " dB";
  else if (action.processor === "eq" && parameter === "frequency") unit = " Hz";
  else if (["compressor", "sidechain"].includes(action.processor) && ["attack", "release"].includes(parameter)) unit = " ms";
  else if (action.processor === "reverb" && parameter === "predelay") unit = " ms";
  else if (action.processor === "reverb" && parameter === "decay") unit = " s";
  else if (action.processor === "compressor" && parameter === "ratio" && action.operation === "set") unit = ":1";
  return `${prefix}${numeric}${unit}`;
}

export default function MixPlanPanel({
  proposal, tracks, busy, comparison, onPreview, onApply, onReject, onEdit,
}: MixPlanPanelProps) {
  const [search, setSearch] = useState("");
  const [target, setTarget] = useState("");
  const [compact, setCompact] = useState(true);
  const planId = proposal?.plan.plan_id;
  useEffect(() => { setSearch(""); setTarget(""); }, [planId]);

  const names = useMemo(() => new Map(tracks.map(track => [track.id, track.name])), [tracks]);
  const name = (id: string) => id === "master" ? "Master" : names.get(id) || id;
  const allGroups = useMemo(() => {
    const grouped = new Map<string, { action: Action; index: number }[]>();
    proposal?.plan.actions.forEach((action, index) => {
      const rows = grouped.get(action.track_id) || [];
      rows.push({ action, index });
      grouped.set(action.track_id, rows);
    });
    return [...grouped.entries()];
  }, [proposal]);
  useEffect(() => {
    if (target && !allGroups.some(([id]) => id === target)) setTarget("");
  }, [allGroups, target]);
  const query = normalize(search.trim());
  const filteredGroups = allGroups.flatMap(([id, actions]) => {
    if (target && id !== target) return [];
    const matching = actions.filter(({ action }) => !query || normalize([
      name(id), id, action.processor, processors[action.processor] || "", action.parameter,
      parameterLabel(action), action.operation, String(action.value), action.reason,
      action.source_track ? name(action.source_track) : "", action.source_track || "",
    ].join(" ")).includes(query));
    return matching.length ? [{ id, actions: matching }] : [];
  });
  const visibleCount = filteredGroups.reduce((total, group) => total + group.actions.length, 0);
  const total = proposal?.plan.actions.length || 0;

  if (!proposal) return (
    <section className="mix-plan-panel mix-plan-panel-empty" aria-label="Mix Plan">
      <Sparkles size={28} aria-hidden="true" />
      <h2>Veja cada decisão antes de aplicar.</h2>
      <p>Prepare uma proposta no AI Mix Engineer ou use Local Mix. O objetivo, as mudanças por track e seus motivos aparecerão aqui.</p>
      <StudioHint label="Ouvir e aplicar o plano" text="Ouça a proposta, aplique e use Desfazer para voltar."/>
    </section>
  );

  return (
    <section className={`mix-plan-panel ${compact ? "mix-plan-compact" : "mix-plan-detailed"}`} aria-label="Leitor do Mix Plan">
      <div key={planId} className="mix-plan-scroll" tabIndex={0} aria-label="Resumo e mudanças da proposta">
        <header className="mix-plan-overview">
          <div className="mix-plan-provenance">
            <span>Origem: <strong>{proposal.plan.source}</strong></span>
            <span>Confiança: <strong>{proposal.plan.confidence}</strong></span>
          </div>
          <h2>{proposal.plan.goal}</h2>
          <p>{proposal.plan.summary}</p>
          <dl className="mix-plan-facts">
            <div><dt>Mudanças</dt><dd>{total}</dd></div>
            <div><dt>Destinos</dt><dd>{allGroups.length}</dd></div>
            <div><dt>Pico da proposta</dt><dd className={proposal.peak >= 0 ? "mix-plan-clipping" : ""}>{fmt(proposal.peak)} <span>dBFS</span></dd></div>
          </dl>
          {proposal.peak >= 0 && <p className="mix-plan-warning" role="status">A proposta atinge ou ultrapassa 0 dBFS. Revise o ganho para evitar clipping.</p>}
          <p className="mix-plan-listening">
            {comparison === "proposal" ? "B selecionado · proposta em Preview" : comparison === "current" ? "A selecionado · mix atual" : comparison === "listen" ? "Comparação selecionada · solo de par" : "Comparação selecionada · áudio original"}
          </p>
        </header>

        {total > 0 && <div className="mix-plan-filters" role="search" aria-label="Filtrar mudanças">
          <label className="mix-plan-search"><span>Buscar no plano</span><div><Search size={17} aria-hidden="true" /><input value={search} onChange={event => setSearch(event.target.value)} placeholder="Track, EQ, parâmetro ou motivo…" type="search" /></div></label>
          <label className="mix-plan-target"><span>Destino</span><select value={target} onChange={event => setTarget(event.target.value)}><option value="">Todos os destinos</option>{allGroups.map(([id]) => <option key={id} value={id}>{name(id)}</option>)}</select></label>
          <div className="mix-plan-filter-summary">
            <span aria-live="polite">{visibleCount} de {total} mudanças</span>
            {(search || target) && <button type="button" onClick={() => { setSearch(""); setTarget(""); }}>Limpar filtros</button>}
            <div className="mix-plan-display" role="group" aria-label="Densidade do leitor">
              <button type="button" aria-pressed={compact} onClick={() => setCompact(true)}>Visão compacta</button>
              <button type="button" aria-pressed={!compact} onClick={() => setCompact(false)}>Detalhada</button>
            </div>
          </div>
        </div>}

        <div className="mix-plan-groups">
          {total === 0 ? <p className="mix-plan-no-results">Este plano não contém mudanças de DSP. Leia a explicação acima ou prepare outra proposta.</p> : visibleCount === 0 ? <p className="mix-plan-no-results">Nenhuma mudança corresponde aos filtros. Limpe a busca ou selecione outro destino para ver o restante do plano.</p> : filteredGroups.map(group => (
            <section className="mix-plan-group" key={group.id} aria-label={`Mudanças em ${name(group.id)}`}>
              <header><div><h3>{name(group.id)}</h3><code>{group.id}</code></div><span>{group.actions.length} {group.actions.length === 1 ? "mudança" : "mudanças"}</span></header>
              <ol className="mix-plan-action-list">
                {group.actions.map(({ action, index }) => <li key={index} value={index + 1}>
                  <div className="mix-plan-action-parameters">
                  <div className="mix-plan-action-heading"><span className="mix-plan-action-number">{String(index + 1).padStart(2, "0")}</span><strong>{processors[action.processor] || action.processor}</strong><span className="mix-plan-operation">{action.operation === "delta" ? "Ajustar em" : action.operation === "set" ? "Definir como" : action.operation}</span></div>
                  <div className="mix-plan-change"><span>{parameterLabel(action)}</span><strong>{valueLabel(action)}</strong></div>
                  <code className="mix-plan-raw">{action.processor} · {action.parameter} · {action.operation} · {String(action.value)}</code>
                  {action.processor === "sidechain" && action.parameter === "source" ? <p className="mix-plan-action-context"><strong>Fonte:</strong> {action.source_track ? name(action.source_track) : "Sem fonte · sidechain desligado"}{action.source_track && <code>{action.source_track}</code>}</p> : action.source_track && <p className="mix-plan-action-context"><strong>Fonte:</strong> {name(action.source_track)} <code>{action.source_track}</code></p>}
                  {(action.start !== null || action.end !== null) && <p className="mix-plan-action-context"><strong>Região:</strong> {action.start === null ? "Não informado" : clock(action.start)} – {action.end === null ? "Não informado" : clock(action.end)}</p>}
                  </div>
                  <p className="mix-plan-reason"><strong>Por quê</strong>{action.reason || "Motivo não informado no plano."}</p>
                </li>)}
              </ol>
            </section>
          ))}
        </div>
      </div>

      <footer className="mix-plan-footer">
        <div className="mix-plan-footer-actions">
          <button type="button" className="mix-plan-preview" disabled={busy || !total} onClick={onPreview} aria-pressed={comparison === "proposal"}><Headphones size={17} />Preview</button>
          <button type="button" className="mix-plan-apply" disabled={busy || !total} onClick={onApply}><Check size={17} />Apply</button>
          <button type="button" disabled={busy} onClick={onReject}><X size={17} />Rejeitar</button>
          <button type="button" disabled={busy} onClick={onEdit}><Code2 size={17} />Editar JSON</button>
        </div>
        <p>Preview e Apply usam o plano inteiro ({total} mudanças). A busca só filtra a leitura. A/B: crossfade de 20 ms com compensação por RMS.</p>
      </footer>
    </section>
  );
}
