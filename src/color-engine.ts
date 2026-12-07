/** Single source of color identity for CSS, canvas, SVG and WebGL. */
export const colorTokens = {
  bg: "#070914", panel: "#101627", raised: "#171f34", border: "#2c3851",
  text: "#ecf2ff", muted: "#a9b6ce", vocals: "#ef6be9", drums: "#43d9f5",
  bass: "#ffb858", other: "#59dba8", master: "#ae8dff", ai: "#bb8bff",
  warning: "#ffd075", error: "#ff778a", success: "#68e8b1",
} as const;
export const roleGroup = (role: string): "vocals" | "drums" | "bass" | "other" =>
  ["lead_vocal", "backing_vocal", "double", "double_l", "double_r", "harmony", "adlib", "whisper", "vocal_other"].includes(role) ? "vocals" :
  ["kick", "snare", "drums", "percussion"].includes(role) ? "drums" : role === "bass" ? "bass" : "other";
export const trackColor = (track?: {role: string}) => colorTokens[track ? roleGroup(track.role) : "other"];
export function installColorTokens() {
  for (const [name,value] of Object.entries(colorTokens)) document.documentElement.style.setProperty(`--ce-${name}`, value);
}
export type RecentProject = {name: string; path: string};
const RECENTS = "stempilot.projects.recent.v1";
export function readRecentProjects(): RecentProject[] {
  try { const data: unknown = JSON.parse(localStorage.getItem(RECENTS) ?? "[]");
    return Array.isArray(data) ? data.filter((p): p is RecentProject => !!p && typeof p.name === "string" && typeof p.path === "string" && p.path.length < 4096).slice(0,8) : [];
  } catch { return []; }
}
export function rememberProject(project: RecentProject): RecentProject[] {
  const list = [project,...readRecentProjects().filter(p=>p.path!==project.path)].slice(0,8);
  try { localStorage.setItem(RECENTS,JSON.stringify(list)); } catch { /* Memory-only fallback. */ }
  return list;
}
