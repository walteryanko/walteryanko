import { useEffect, useRef, useState } from "react";
import { Activity, RefreshCw } from "lucide-react";
import { api } from "./api";
import { fmt, type Project } from "./types";

export interface HealthReport {
  overall: number;
  categories: { name: string; score: number; status: "ok" | "attention" | "warning"; detail: string }[];
  peak_dbfs: number;
  rms_dbfs: number;
  headroom_db: number;
  note: string;
}

export default function MixHealth({ project, busy = false }: { project: Project; busy?: boolean }) {
  const [report, setReport] = useState<HealthReport | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const inFlight = useRef(false);
  const revision = `${project.id}:${project.modified}:${project.version_index}`;
  useEffect(() => { setReport(null); setError(""); }, [project.id]);
  useEffect(() => {
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    if (busy || !project.tracks.length) return;
    const run = async () => {
      if (disposed) return;
      if (inFlight.current || document.hidden) {
        timer = setTimeout(run, 350);
        return;
      }
      inFlight.current = true;
      setLoading(true);
      try {
        const next = await api<HealthReport>("mix_health");
        if (!disposed) { setReport(next); setError(""); }
      } catch (cause) {
        if (!disposed) setError(cause instanceof Error ? cause.message : "Não foi possível calcular os indicadores da mix.");
      } finally {
        inFlight.current = false;
        if (!disposed) setLoading(false);
      }
    };
    timer = setTimeout(run, 250);
    return () => { disposed = true; clearTimeout(timer); };
  }, [revision, refresh, busy, project.tracks.length]);

  return (
    <section className="mix-health" aria-labelledby="mix-health-title" aria-busy={loading}>
      <div className="spectrum-section-heading">
        <div><span className="spectrum-kicker"><Activity size={13} /> MIX HEALTH · MIX ATUAL</span><h3 id="mix-health-title">Pontos de atenção</h3></div>
        <div className="health-summary">
          {report && <span><strong>{fmt(report.overall, 0)}</strong> / 100 <small>índice heurístico</small></span>}
          <button disabled={busy || loading} onClick={() => setRefresh((value) => value + 1)} aria-label="Recalcular Mix Health"><RefreshCw size={13} /> Recalcular</button>
        </div>
      </div>
      {error && <p className="spectrum-error" role="status">{error}</p>}
      {!report && !error && <p className="spectrum-note">{loading ? "Calculando indicadores locais…" : "Os indicadores ficam disponíveis após carregar áudio."}</p>}
      {report && <>
        <div className="health-categories">
          {report.categories.map((category) => <details className={`health-category health-${category.status}`} key={category.name}>
            <summary><span>{category.name}</span><strong>{fmt(category.score, 0)}</strong><i><b style={{ width: `${Math.min(100, Math.max(0, category.score))}%` }} /></i></summary>
            <p>{category.detail}</p>
          </details>)}
        </div>
        <p className="spectrum-note">{report.note || "Indicadores aproximados das stems e dos parâmetros da mix. Não medem qualidade artística nem substituem a escuta."} Headroom e dinâmica deste painel são calculados nos primeiros 20 segundos; a exportação verifica o arquivo completo.</p>
      </>}
    </section>
  );
}
