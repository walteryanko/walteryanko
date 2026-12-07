import { invoke, isTauri } from "@tauri-apps/api/core";
export const native = isTauri();
export async function api<T = unknown>(
  op: string,
  data: unknown = {},
): Promise<T> {
  if (native) return invoke<T>("api", { op, data });
  throw new Error(
    "Abra o aplicativo desktop instalado para usar o motor de áudio e acessar seus arquivos.",
  );
}
export const action = (
  track_id: string,
  processor: string,
  parameter: string,
  value: number,
  source_track: string | null = null,
) => ({
  track_id,
  processor,
  parameter,
  operation: "set",
  value,
  reason: "Ajuste manual pelo produtor",
  start: null,
  end: null,
  source_track,
});
