import { BufferGeometry, Color, Float32BufferAttribute } from "three";
import type { Track } from "./types";
import { BAND_COLORS, spectralBands } from "./visual-mix.ts";

/** Closed radial volume: radius of each horizontal slice is measured frequency-band energy. */
export function spectralGeometry(track: Track, segments: number) {
  const bands = spectralBands(track), max = Math.max(...bands, 0.001);
  const vertices: number[] = [], vertexColors: number[] = [], indices: number[] = [];
  const levels = [0, ...bands.map(b => 0.16 + Math.sqrt(b / max) * 0.64), 0];
  for (let level = 0; level < levels.length; level++) {
    const color = new Color(BAND_COLORS[Math.min(7, Math.max(0, level - 1))]);
    for (let j = 0; j <= segments; j++) {
      const angle = j / segments * Math.PI * 2;
      vertices.push(Math.cos(angle) * levels[level], (level / (levels.length - 1) - 0.5) * 2, Math.sin(angle) * levels[level]);
      vertexColors.push(color.r, color.g, color.b);
      if (level < levels.length - 1 && j < segments) {
        const a = level * (segments + 1) + j, b = a + segments + 1;
        indices.push(a, b, a + 1, b, b + 1, a + 1);
      }
    }
  }
  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new Float32BufferAttribute(vertices, 3));
  geometry.setAttribute("color", new Float32BufferAttribute(vertexColors, 3));
  geometry.setIndex(indices); geometry.computeVertexNormals();
  return geometry;
}
