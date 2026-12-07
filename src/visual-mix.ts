import type { Project, Status, Track } from "./types";

export const MACROS = [
  { name: "prominence", label: "PROMINENCE", help: "Presença: combina ganho, EQ, dinâmica, ambience e espaço entre tracks." },
  { name: "warmth", label: "WARMTH", help: "Calor: balanço de graves/agudos e saturação moderada." },
  { name: "punch", label: "PUNCH", help: "Impacto: ataque e quantidade de compressão." },
  { name: "depth", label: "DEPTH", help: "Profundidade: send, nível e balanço de altas frequências." },
  { name: "width", label: "WIDTH", help: "Largura: processamento mid/side. Não cria estéreo em uma fonte mono." },
  { name: "brightness", label: "BRIGHTNESS", help: "Brilho: equalização da região de altas frequências." },
  { name: "aggression", label: "AGGRESSION", help: "Agressividade: harmônicos por saturação e presença." },
  { name: "air", label: "AIR", help: "Ar: equalização suave do extremo agudo." },
] as const;
export type MacroName = (typeof MACROS)[number]["name"];
export interface MaskingPair {
  a: string;
  b: string;
  region: [number, number];
  severity: string;
  score: number;
  note: string;
}
export interface VisualMixProps {
  project: Project;
  status: Status;
  selected: string | null;
  onSelect: (id: string) => void;
  onPan: (id: string, value: number) => void;
  onMacro: (id: string, name: MacroName, value: number) => void;
  onToggle: (id: string, key: "mute" | "solo") => void;
  quality?: "low" | "balanced" | "high";
  reducedMotion?: boolean;
  disabled?: boolean;
  masking?: MaskingPair[];
  onMasking?: (action: "listen" | "preview" | "ignore", pair: MaskingPair) => void;
}
export const clamp = (n: number, min = 0, max = 1) =>
  Math.min(max, Math.max(min, Number.isFinite(n) ? n : min));
export const macroValue = (project: Project, id: string, name: MacroName) => {
  if (name === "width") return clamp((project.mix.tracks[id]?.width ?? 1) / 2);
  return clamp(project.mix.macro_values?.[id]?.[name] ?? 0.5);
};
export const BAND_COLORS = ["#3d7bbc", "#468bd6", "#53b8d3", "#54d7cf", "#8bd3c5", "#b6bae4", "#be91eb", "#dfc0f5"];
export const spectralBands = (track: Track): number[] =>
  Array.from({ length: 8 }, (_, i) => clamp(track.metrics.bands[i] ?? 0));
export const sourceSize = (track: Track, gain: number): number =>
  0.5 + clamp((track.metrics.active_rms_dbfs + gain + 42) / 36) * 0.6;
export const spectralDensity = (track: Track): number => {
  const bands = spectralBands(track);
  const sum = bands.reduce((a, b) => a + b, 0);
  if (!sum) return 0;
  return bands.reduce((total, x) => x ? total - (x / sum) * Math.log2(x / sum) : total, 0) / 3;
};
export const envelope = (db: number | undefined): number =>
  clamp(Math.pow(10, clamp(db ?? -120, -120, 6) / 20));
export const pairKey = (pair: MaskingPair) => `${pair.a}:${pair.b}:${pair.region.join("-")}`;
export const hzLabel = (hz: number) => hz >= 1000 ? `${+(hz / 1000).toFixed(1)} kHz` : `${Math.round(hz)} Hz`;

/** A symmetric spectral silhouette. Every radius comes from measured source band energy. */
export function spectralPath(track: Track, width: number, height: number): string {
  const bands = spectralBands(track);
  const max = Math.max(0.001, ...bands);
  const points = bands.map((band, i) => ({
    x: -width / 2 + (i / 7) * width,
    y: (0.13 + 0.87 * Math.sqrt(band / max)) * height / 2,
  }));
  const top = points.map(p => `${p.x.toFixed(1)},${(-p.y).toFixed(1)}`).join(" L ");
  const bottom = [...points].reverse().map(p => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" L ");
  return `M ${top} L ${bottom} Z`;
}
