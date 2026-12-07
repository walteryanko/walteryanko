import type { EqBand, Metrics, Plan } from './types';

/** Native DSP contracts. Null loudness values mean insufficient signal/window, never zero LUFS. */
export interface LoudnessMetrics {
  sample_rate: number; channels: number; frames: number; duration_seconds: number;
  integrated_lufs: number | null; momentary_lufs: number | null; short_term_lufs: number | null;
  max_momentary_lufs: number | null; max_short_term_lufs: number | null; lra_lu: number | null;
  sample_peak_dbfs: number | null; true_peak_dbtp: number | null; rms_dbfs: number | null;
  crest_factor_db: number | null; correlation: number | null; stereo_width_ratio: number | null;
  lra_is_stable: boolean; clipped_samples: number; true_peak_oversample_factor: number;
  measurement_method: string;
}
export interface MasterState {
  enabled: boolean;
  input_trim: { enabled: boolean; gain: number };
  eq: { enabled: boolean; bands: EqBand[] };
  dynamic_eq: { enabled: boolean; bands: { enabled: boolean; frequency: number; q: number; threshold: number; range: number; attack: number; release: number }[] };
  compressor: { enabled: boolean; threshold: number; ratio: number; attack: number; release: number; makeup: number; mix: number };
  imaging: { enabled: boolean; low_width: number; mid_width: number; high_width: number; low_split_hz: number; high_split_hz: number; mono_low_enabled: boolean; mono_low_hz: number };
  saturation: { enabled: boolean; drive: number; mix: number; output: number };
  clipper: { enabled: boolean; threshold: number; ceiling: number; softness: number };
  limiter: { enabled: boolean; input_gain: number; ceiling: number; release: number; lookahead: number };
  output: { enabled: boolean; gain: number };
}
export interface MasterTarget { name: string; integrated_lufs: number; true_peak_dbtp: number }
export interface MasterAction { module: string; parameter: string; operation: 'set' | 'delta'; value: number; reason: string }
export interface MasterPlan { plan_id: string; goal: string; summary: string; source: string; confidence: string; actions: MasterAction[] }
export interface DoctorIssue { id: string; category: string; severity: string; title: string; detail: string; confidence: string; frequency_hz: [number, number] | null; track_ids: string[]; master_plan: MasterPlan | null; mix_plan: Plan | null }
export interface MasterAnalysis { metrics: LoudnessMetrics; spectral: Metrics; doctor: DoctorIssue[]; scope: 'full_program'; revision: number }
export interface MasterReference { name: string; sha256: string; metrics: LoudnessMetrics; spectral: Metrics }
export interface MasterProposal { plan: MasterPlan; state: MasterState; target: MasterTarget; analysis: MasterAnalysis; current_analysis: MasterAnalysis }
export type MasterComparison = 'current' | 'pre_master' | 'master_proposal' | 'reference';
export type TranslationPreset = 'bypass' | 'mono' | 'phone' | 'laptop' | 'small_speaker' | 'cheap_earbuds' | 'club';
export interface MasterSession { proposal: MasterProposal | null; analysis: MasterAnalysis | null; pre_master_analysis: MasterAnalysis | null; reference: MasterReference | null; translation: TranslationPreset; match_loudness: boolean }
export interface MasterMeters { input_peak_dbfs: number; trimmed_peak_dbfs: number; output_peak_dbfs: number; input_headroom_db: number; output_headroom_db: number; dynamic_eq_reduction_db: number[]; compressor_reduction_db: number; clipper_reduction_db: number; limiter_reduction_db: number; correlation: number | null; fault: boolean }
export interface MasterFeatureFlags { mastering_v2: boolean; ai_master_engineer: boolean; translation_lab: boolean; section_intelligence: boolean; mix_doctor: boolean }

export const MASTER_TARGETS: MasterTarget[] = [
  {name:'Streaming Balanced',integrated_lufs:-14,true_peak_dbtp:-1},
  {name:'Dynamic',integrated_lufs:-18,true_peak_dbtp:-1},
  {name:'Loud Modern',integrated_lufs:-9,true_peak_dbtp:-1},
  {name:'Club-Oriented',integrated_lufs:-8,true_peak_dbtp:-1},
];
export const MASTER_MODULES = [
  ['input_trim','Input Trim'],['eq','Corrective EQ'],['dynamic_eq','Dynamic EQ'],['compressor','Glue Compressor'],
  ['imaging','Stereo Imaging'],['saturation','Saturation'],['clipper','Clipper'],['output','Output Trim'],['limiter','Peak Limiter'],
] as const;
export const MASTER_BANDS = ['20–80 Hz','80–160 Hz','160–350 Hz','350 Hz–1 kHz','1–2.5 kHz','2.5–5 kHz','5–10 kHz','10–22 kHz'];
export const MASTER_BAND_EDGES = [20,80,160,350,1000,2500,5000,10000,22000];
export function measured(value: number | null | undefined, decimals = 1) { return typeof value === 'number' && Number.isFinite(value) ? value.toFixed(decimals) : '—'; }
export function metricDelta(a: number | null | undefined, b: number | null | undefined, decimals = 1) {
  if (typeof a !== 'number' || typeof b !== 'number' || !Number.isFinite(a) || !Number.isFinite(b)) return '—';
  const d = a - b; return `${d > 0 ? '+' : ''}${d.toFixed(decimals)}`;
}
/** Ratio of normalized band energies; tonal tendency, not absolute level or perceptual equality. */
export function spectralDelta(a: number | undefined, b: number | undefined) { return a && b && a > 0 && b > 0 ? metricDelta(10*Math.log10(a),10*Math.log10(b)) : '—'; }
export function amendedPlan(previous: MasterPlan | null, actions: MasterAction[]): MasterPlan {
  const keys = new Set(actions.map(a => `${a.module}.${a.parameter}`));
  return { plan_id: `manual-master-${Date.now()}`, goal: 'Ajustar master manualmente', summary: 'Ajustes propostos pelo produtor. Preview e Apply usam todas as ações abaixo.', source:'manual', confidence:'High', actions:[...(previous?.actions ?? []).filter(a => !keys.has(`${a.module}.${a.parameter}`)),...actions] };
}
