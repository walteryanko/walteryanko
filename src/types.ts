import type { MasterState, MasterTarget, MasterSession, MasterMeters, MasterFeatureFlags } from './master-types';
export interface EqBand {
  kind: string;
  frequency: number;
  gain: number;
  q: number;
  enabled: boolean;
}
export interface Processing {
  gain: number;
  pan: number;
  width: number;
  mute: boolean;
  solo: boolean;
  eq: EqBand[];
  compressor: {
    enabled: boolean;
    threshold: number;
    ratio: number;
    attack: number;
    release: number;
    makeup: number;
    mix: number;
  };
  saturation: { drive: number; mix: number; output: number };
  send: number;
  sidechain: {
    source: string | null;
    threshold: number;
    amount: number;
    attack: number;
    release: number;
  };
}
export interface Metrics {
  peak_dbfs: number;
  rms_dbfs: number;
  active_rms_dbfs: number;
  approx_loudness: number;
  crest_factor: number;
  dynamic_range: number;
  spectral_centroid: number;
  low_energy_ratio: number;
  bands: number[];
  stereo_width: number;
  correlation: number;
  transient_activity: number;
  spectral_flatness?: number;
  sibilance_proxy: number;
}
export interface Track {
  id: string;
  name: string;
  role: string;
  file: string;
  sha256: string;
  duration: number;
  sample_rate: number;
  channels: number;
  waveform: [number, number][];
  metrics: Metrics;
  color: number;
}
export interface Mix {
  console?: import("./ConsolePanel").ConsoleState;
  vocal?: {tracks:Record<string,import("./vocal-types").VocalState>;lead:string|null;bypass:boolean};
  mastering?: MasterState;
  master_target?: MasterTarget;
  tracks: Record<string, Processing>;
  buses?: Record<string, { gain: number; mute: boolean }>;
  routing?: Record<string, string>;
  macro_values?: Record<string, Record<string, number>>;
  master: number;
  reverb: { decay: number; predelay: number; damping: number; wet: number };
}
export interface Action {
  track_id: string;
  processor: string;
  parameter: string;
  operation: string;
  value: number;
  reason: string;
  start: number | null;
  end: number | null;
  source_track: string | null;
}
export interface Plan {
  plan_id: string;
  goal: string;
  summary: string;
  source: string;
  confidence: string;
  actions: Action[];
}
export interface Project {
  music?: import("./music-tools").MusicState;
  full_auto?: import("./FullAutoPanel").FullAutoJournal | null;
  feature_flags?: MasterFeatureFlags;
  id: string;
  name: string;
  sample_rate: number;
  tracks: Track[];
  mix: Mix;
  automation: Action[];
  sections: { id: string; name: string; start: number; end: number }[];
  versions: {
    id: string;
    name: string;
    at: number;
    mix: Mix;
    plan: Plan | null;
  }[];
  version_index: number;
  plans: Plan[];
  messages: { who: string; text: string; at: number }[];
  selected_track?: string | null;
  loop_start: number;
  loop_end: number;
  modified: number;
}
export interface Session {
  vocal?: import("./vocal-types").VocalRuntime;
  recovery?: {recovered:boolean;note:string}|null;
  memory_budget?: {aggregate_minutes:number;estimated_managed_bytes:number;source_pcm_bytes:number;disk_backed_tracks:number;scope:string};
  mastering?: MasterSession;
  project: Project;
  path: string;
  comparison: string;
  original_master?: boolean;
  ui_state?: {selected_track?: string | null; mode?: string; zoom?: number};
  music_analysis?: {bpm?:number; key?:string; [key:string]:unknown};
  proposal: {
    plan: Plan;
    peak: number;
    rms: number;
    current_rms: number;
  } | null;
  suggestions: {
    title: string;
    detail: string;
    confidence: string;
    plan: Plan;
  }[];
  warnings?: string[];
  masking?: { a: string; b: string; region: [number, number]; severity: string; score: number; note: string }[];
}
export interface Settings {
  model: string;
  enabled: boolean;
  key_configured: boolean;
  version: string;
  audio_local: boolean;
  visual_quality?: "low" | "medium" | "high";
  analyzer_fps?: number;
  reduced_motion?: boolean;
  autosave_seconds?: number;
  buffer_frames?: number;
  output_device?: string;
}
export interface Status {
  master_meters?: MasterMeters;
  playing: boolean;
  position: number;
  peak: number;
  rms: number;
  headroom: number;
  clipping: boolean;
  dsp_load: number;
  tracks: Record<string, number>;
  reduction: Record<string, number>;
  error: string | null;
  device: string;
  sample_rate: number;
  loop_enabled: boolean;
}
export const roles = [
  "kick",
  "snare",
  "drums",
  "percussion",
  "bass",
  "guitar",
  "keys",
  "synth",
  "lead_vocal",
  "backing_vocal",
  "fx",
  "other",
];
export const fmt = (n: number, decimals = 1) =>
  Number.isFinite(n) ? n.toFixed(decimals) : "—";
export const clock = (s: number) =>
  `${Math.floor(s / 60)
    .toString()
    .padStart(2, "0")}:${Math.floor(s % 60)
    .toString()
    .padStart(2, "0")}.${Math.floor((s % 1) * 1000)
    .toString()
    .padStart(3, "0")}`;

/** The same non-destructive event extent used by the Rust transport. */
export function projectDuration(project:Pick<Project,"tracks"|"music">):number {return Math.max(0,...project.tracks.map(t=>project.music?.clips[t.id]?.reduce((end,c)=>Math.max(end,c.start+c.length),0)??t.duration));}

/** Requested visual update rate, bounded independently of audio processing. */
export function statusPollInterval(lowVisual:boolean,fps=12):number {return lowVisual?400:1000/Math.max(4,Math.min(30,Number.isFinite(fps)?fps:12));}
