import { trackColor } from "./color-engine";
import { memo, useEffect, useRef, useState } from "react";
import { fmt, type Track, type EqBand } from "./types";
export const Waveform = memo(function Waveform({ track }: { track: Track }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const draw = () => {
      const r = canvas.getBoundingClientRect();
      const d = window.devicePixelRatio || 1;
      canvas.width = r.width * d;
      canvas.height = r.height * d;
      const ctx = canvas.getContext("2d")!;
      ctx.scale(d, d);
      ctx.clearRect(0, 0, r.width, r.height);
      ctx.strokeStyle = trackColor(track);
      ctx.globalAlpha = 0.78;
      ctx.beginPath();
      const bins = track.waveform;
      for (let x = 0; x < r.width; x++) {
        const i = Math.floor((x / r.width) * bins.length);
        const v = bins[i] || [0, 0];
        ctx.moveTo(x, r.height / 2 - v[1] * r.height * 0.43);
        ctx.lineTo(x, r.height / 2 - v[0] * r.height * 0.43);
      }
      ctx.stroke();
    };
    const observer = new ResizeObserver(draw);
    observer.observe(canvas);
    draw();
    return () => observer.disconnect();
  }, [track]);
  return <canvas aria-label={`Waveform de ${track.name}`} ref={ref} />;
});
export function Meter({
  db,
  vertical = false,
}: {
  db: number;
  vertical?: boolean;
}) {
  return (
    <div
      className={`meter ${vertical ? "vertical" : ""}`}
      aria-label={`Pico ${fmt(db)} dBFS`}
    >
      <i
        style={
          vertical
            ? {
                height: `${Math.max(0, Math.min(100, ((db + 60) / 60) * 100))}%`,
              }
            : {
                width: `${Math.max(0, Math.min(100, ((db + 60) / 60) * 100))}%`,
              }
        }
        className={db >= 0 ? "clip" : ""}
      />
    </div>
  );
}
export function Control({
  label,
  value,
  min,
  max,
  step = 0.1,
  unit = "",
  onCommit,
  disabled = false,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  onCommit: (v: number) => void;
  disabled?: boolean;
}) {
  const [draft, setDraft] = useState(value);
  const previous = useRef(value);
  useEffect(() => {
    setDraft(value);
    previous.current = value;
  }, [value]);
  const commit = () => {
    if (Number.isFinite(draft) && draft !== previous.current) {
      previous.current = draft;
      onCommit(draft);
    }
  };
  return (
    <label className="control">
      <span>
        {label}
        <output>
          {fmt(draft, step >= 1 ? 0 : 1)} <small>{unit}</small>
        </output>
      </span>
      <input
        aria-label={label}
        disabled={disabled}
        type="range"
        min={min}
        max={max}
        step={step}
        value={draft}
        onChange={(e) => setDraft(+e.target.value)}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
      />
    </label>
  );
}
function response(e: EqBand, hz: number, sr: number) {
  if (!e.enabled) return 0;
  const w = (2 * Math.PI * Math.min(e.frequency, sr * 0.475)) / sr,
    c = Math.cos(w),
    s = Math.sin(w),
    alpha = s / (2 * e.q),
    a = 10 ** (e.gain / 40),
    beta = 2 * Math.sqrt(a) * alpha;
  let co: number[];
  switch (e.kind) {
    case "highpass":
      co = [(1 + c) / 2, -(1 + c), (1 + c) / 2, 1 + alpha, -2 * c, 1 - alpha];
      break;
    case "lowpass":
      co = [(1 - c) / 2, 1 - c, (1 - c) / 2, 1 + alpha, -2 * c, 1 - alpha];
      break;
    case "lowshelf":
      co = [
        a * (a + 1 - (a - 1) * c + beta),
        2 * a * (a - 1 - (a + 1) * c),
        a * (a + 1 - (a - 1) * c - beta),
        a + 1 + (a - 1) * c + beta,
        -2 * (a - 1 + (a + 1) * c),
        a + 1 + (a - 1) * c - beta,
      ];
      break;
    case "highshelf":
      co = [
        a * (a + 1 + (a - 1) * c + beta),
        -2 * a * (a - 1 + (a + 1) * c),
        a * (a + 1 + (a - 1) * c - beta),
        a + 1 - (a - 1) * c + beta,
        2 * (a - 1 - (a + 1) * c),
        a + 1 - (a - 1) * c - beta,
      ];
      break;
    default:
      co = [
        1 + alpha * a,
        -2 * c,
        1 - alpha * a,
        1 + alpha / a,
        -2 * c,
        1 - alpha / a,
      ];
  }
  const omega = (2 * Math.PI * hz) / sr;
  const mag = (v: number[]) => {
    const re = v[0] + v[1] * Math.cos(omega) + v[2] * Math.cos(2 * omega),
      im = -v[1] * Math.sin(omega) - v[2] * Math.sin(2 * omega);
    return re * re + im * im;
  };
  return (
    10 * Math.log10(Math.max(1e-12, mag(co.slice(0, 3)) / mag(co.slice(3))))
  );
}
export function EqGraph({
  bands,
  sr,
  selected,
  onSelect,
  onMove,
}: {
  bands: EqBand[];
  sr: number;
  selected: number;
  onSelect: (n: number) => void;
  onMove: (index: number, f: number, g: number) => void;
}) {
  const ref = useRef<SVGSVGElement>(null);
  const drag = useRef<{ index: number; f: number; g: number } | null>(null);
  const [ghost, setGhost] = useState<{
    index: number;
    f: number;
    g: number;
  } | null>(null);
  const display = bands.map((b, i) =>
    ghost?.index === i ? { ...b, frequency: ghost.f, gain: ghost.g } : b,
  );
  let path = "";
  for (let x = 0; x <= 280; x += 2) {
    const hz = 20 * 1000 ** (x / 280);
    const db = display.reduce((sum, e) => sum + response(e, hz, sr), 0);
    path += `${x ? "L" : "M"}${x} ${72 - Math.max(-24, Math.min(24, db)) * 3} `;
  }
  return (
    <svg
      ref={ref}
      viewBox="0 0 280 144"
      className="eq-graph"
      aria-label="EQ paramétrico: arraste os pontos para editar"
      onPointerMove={(e) => {
        if (!drag.current || !ref.current) return;
        const r = ref.current.getBoundingClientRect();
        const x = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)),
          y = (e.clientY - r.top) / r.height;
        const d = {
          index: drag.current.index,
          f: Math.round(20 * 1000 ** x),
          g:
            drag.current.index < 2
              ? 0
              : Math.max(-18, Math.min(18, (0.5 - y) * 48)),
        };
        drag.current = d;
        setGhost(d);
      }}
      onPointerUp={() => {
        if (drag.current) {
          const d = drag.current;
          onMove(d.index, d.f, d.g);
          drag.current = null;
          setGhost(null);
        }
      }}
      onPointerCancel={() => {
        drag.current = null;
        setGhost(null);
      }}
    >
      {[40, 100, 1000, 10000].map((f) => (
        <line
          key={f}
          x1={(Math.log(f / 20) / Math.log(1000)) * 280}
          x2={(Math.log(f / 20) / Math.log(1000)) * 280}
          y1="0"
          y2="144"
        />
      ))}
      {[-12, 0, 12].map((db) => (
        <line key={db} x1="0" x2="280" y1={72 - db * 3} y2={72 - db * 3} />
      ))}
      <path d={path} />
      {display.map((e, i) => (
        <circle
          key={i}
          r={selected === i ? 5 : 3.5}
          cx={(Math.log(e.frequency / 20) / Math.log(1000)) * 280}
          cy={72 - e.gain * 3}
          className={e.enabled ? "active" : ""}
          onPointerDown={(event) => {
            event.currentTarget.setPointerCapture(event.pointerId);
            onSelect(i);
            drag.current = { index: i, f: e.frequency, g: e.gain };
          }}
        >
          <title>
            {i < 4
              ? ["HPF", "LPF", "Low shelf", "High shelf"][i]
              : `Band ${i - 3}`}
            : {e.frequency} Hz
          </title>
        </circle>
      ))}
    </svg>
  );
}
