import type { Action, Plan, Project } from "./types";

export interface MaskingCandidate {
  a: string;
  b: string;
  region: [number, number];
  severity: string;
  score: number;
  note: string;
}

export const SPECTRAL_BANDS = [20, 80, 160, 350, 1000, 2500, 5000, 10000, 22000];
export const maskingKey = (m: MaskingCandidate) =>
  `${[m.a, m.b].sort().join(":")}:${m.region.join(":")}`;

export function spectrumPath(
  frequencies: number[],
  decibels: number[],
  minHz: number,
  maxHz: number,
  floor: number,
  width: number,
  height: number,
) {
  if (!(minHz > 0 && maxHz > minHz && floor < 0 && width > 0 && height > 0)) return "";
  let path = "";
  let contiguous = false;
  for (let i = 0; i < Math.min(frequencies.length, decibels.length); i++) {
    const frequency = frequencies[i], db = decibels[i];
    if (!Number.isFinite(frequency) || !Number.isFinite(db) || frequency < minHz || frequency > maxHz) {
      contiguous = false;
      continue;
    }
    const x = Math.log(frequency / minHz) / Math.log(maxHz / minHz) * width;
    const y = Math.max(0, Math.min(1, db / floor)) * height;
    path += `${contiguous ? "L" : "M"}${x.toFixed(2)} ${y.toFixed(2)} `;
    contiguous = true;
  }
  return path.trim();
}

/** A transparent, conservative candidate. The native validator is still authoritative. */
export function maskingProposal(project: Project, candidate: MaskingCandidate): Plan {
  const a = project.tracks.find((track) => track.id === candidate.a);
  const b = project.tracks.find((track) => track.id === candidate.b);
  if (!a || !b || a.id === b.id) throw new Error("As tracks desta sugestão não estão mais no projeto.");
  const [low, high] = candidate.region;
  if (!Number.isFinite(low) || !Number.isFinite(high) || low < 20 || high <= low || high > 24000) {
    throw new Error("A região de frequência desta sugestão é inválida.");
  }
  const protectedRoles = ["lead_vocal", "kick", "snare"];
  const target = protectedRoles.includes(a.role) ? b : protectedRoles.includes(b.role) ? a : b;
  const other = target.id === a.id ? b : a;
  const processing = project.mix.tracks[target.id];
  if (!processing) throw new Error("O estado de áudio da track não está disponível.");
  const band = processing.eq.findIndex((eq, index) => index >= 4 && index < 8 && !eq.enabled);
  if (band < 0) throw new Error("As quatro bandas paramétricas desta track já estão em uso. Libere uma banda no Inspector antes de criar esta proposta.");
  const frequency = Math.round(Math.min(20000, Math.sqrt(low * high)));
  const gain = target.role === "bass" ? -1.6 : -1.2;
  const reason = `Possível sobreposição com ${other.name} em ${Math.round(low)}–${Math.round(high)} Hz nas stems de origem. Testar um corte discreto e confirmar ouvindo.`;
  const set = (parameter: string, value: number): Action => ({
    track_id: target.id,
    processor: "eq",
    parameter: `${band}.${parameter}`,
    operation: "set",
    value,
    reason,
    start: null,
    end: null,
    source_track: null,
  });
  return {
    plan_id: `spectrum-${crypto.randomUUID()}`,
    goal: `Abrir espaço entre ${a.name} e ${b.name}`,
    summary: `${target.name}: testar ${gain.toFixed(1)} dB em ${frequency} Hz, Q 1,2. É uma hipótese baseada nas stems de origem; compare o resultado antes de aplicar.`,
    source: "Local Spectrum Lab",
    confidence: "Experimental",
    actions: [set("frequency", frequency), set("gain", gain), set("q", 1.2), set("enabled", 1)],
  };
}
