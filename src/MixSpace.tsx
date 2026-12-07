import { trackColor } from "./color-engine";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  AmbientLight, BufferGeometry, CanvasTexture, DirectionalLight, DoubleSide,
  Float32BufferAttribute, GridHelper, Group, Line, LineBasicMaterial, Mesh,
  MeshBasicMaterial, MeshStandardMaterial, PerspectiveCamera, Plane, Raycaster,
  Scene, Sprite, SpriteMaterial, Vector2, Vector3, WebGLRenderer,
} from "three";
import { type Track } from "./types";
import { clamp, envelope, macroValue, pairKey, sourceSize, spectralDensity, type MaskingPair, type VisualMixProps } from "./visual-mix";
import { MaskingDetails, MaskingList, VisualMixControls } from "./VisualMixControls";
import MixCanvas from "./MixCanvas";
import { spectralGeometry } from "./visual-volume";
import "./visual-mix.css";

function label(text: string, color: string, width = 3) {
  const canvas = document.createElement("canvas"); canvas.width = 512; canvas.height = 80;
  const context = canvas.getContext("2d");
  if (context) {
    context.font = "500 28px Segoe UI, sans-serif"; context.textAlign = "center";
    context.textBaseline = "middle"; context.fillStyle = color;
    context.fillText(text.length > 30 ? `${text.slice(0, 29)}…` : text, 256, 40, 496);
  }
  const texture = new CanvasTexture(canvas);
  const sprite = new Sprite(new SpriteMaterial({ map: texture, transparent: true, depthTest: false }));
  sprite.scale.set(width, width * 80 / 512, 1);
  return sprite;
}
interface SourceObject {
  track: Track; group: Group; body: Mesh<BufferGeometry, MeshStandardMaterial>;
  halo: Mesh<BufferGeometry, MeshBasicMaterial>; label: Sprite; envelope: number; pulse: number;
}
interface SpatialDrag {
  id: string; clientX: number; clientY: number; pan: number; prominence: number; depth: number;
  nextPan: number; nextProminence: number; nextDepth: number; axis: "pan" | "prominence" | "depth" | null;
  depthGesture: boolean; plane: Plane; origin: Vector3;
}

export default function MixSpace(props: VisualMixProps) {
  const host = useRef<HTMLDivElement>(null);
  const latest = useRef(props);
  useLayoutEffect(() => { latest.current = props; });
  const [failure, setFailure] = useState<string | null>(null);
  const [pair, setPair] = useState<MaskingPair | null>(null);
  const [gesture, setGesture] = useState<string | null>(null);
  const [cameraAngle, setCameraAngle] = useState(0);
  const [cameraZoom, setCameraZoom] = useState(1);
  const view = useRef({ angle: 0, zoom: 1 });
  useLayoutEffect(() => { view.current = { angle: cameraAngle, zoom: cameraZoom }; }, [cameraAngle, cameraZoom]);
  const quality = props.quality ?? "balanced";
  // Meter updates never rebuild geometries. Analysis changes do, once, outside the audio thread.
  const geometryKey = useMemo(() => JSON.stringify(props.project.tracks.map(t => [t.id, t.name, t.color, t.metrics.bands, t.metrics.active_rms_dbfs, t.metrics.stereo_width, t.metrics.spectral_centroid])), [props.project.tracks]);
  const maskingKey = JSON.stringify((props.masking ?? []).slice(0, 16).map(pairKey));

  useEffect(() => {
    const element = host.current;
    if (!element || failure) return;
    let renderer: WebGLRenderer;
    try {
      renderer = new WebGLRenderer({ antialias: quality !== "low", alpha: false, powerPreference: "low-power" });
    } catch {
      setFailure("O WebGL não ficou disponível. O Mix Canvas mantém os mesmos controles e o áudio continua no motor nativo.");
      return;
    }
    renderer.setClearColor(0x070e18);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, quality === "high" ? 1.5 : 1));
    renderer.domElement.setAttribute("aria-label", "Mix Space 3D. Arraste uma fonte para editar; use os controles laterais para navegação por teclado.");
    renderer.domElement.setAttribute("role", "img");
    element.appendChild(renderer.domElement);
    const scene = new Scene(), camera = new PerspectiveCamera(43, 1, 0.1, 100);
    scene.add(new AmbientLight(0xc7e6ff, 2));
    const light = new DirectionalLight(0xffffff, 3); light.position.set(3, 8, 6); scene.add(light);
    const grid = new GridHelper(12, 12, 0x304956, 0x182c3a); grid.position.y = -1.6; scene.add(grid);
    const axisMaterial = new LineBasicMaterial({ color: 0x3c6576, transparent: true, opacity: 0.6 });
    const axis = new Line(new BufferGeometry().setFromPoints([new Vector3(-5.3, -1.6, 3), new Vector3(5.3, -1.6, 3)]), axisMaterial); scene.add(axis);
    const axes: [string, Vector3, number][] = [["LEFT", new Vector3(-5, -1.8, 3.4), 1.6], ["RIGHT", new Vector3(5, -1.8, 3.4), 1.6], ["FRONT", new Vector3(0, -1.8, 4), 2], ["BACK", new Vector3(0, -1.8, -4), 2], ["MORE PROMINENT", new Vector3(0, 4.6, 0), 3]];
    axes.forEach(([text, position, width]) => { const s = label(text, "#7096aa", width); s.position.copy(position); scene.add(s); });
    const objects = new Map<string, SourceObject>();
    for (const track of latest.current.project.tracks) {
      const geometry = spectralGeometry(track, quality === "high" ? 28 : quality === "low" ? 12 : 20);
      const material = new MeshStandardMaterial({ vertexColors: true, roughness: 0.65, metalness: 0.12, transparent: true, opacity: 0.82, side: DoubleSide, depthWrite: true });
      const body = new Mesh(geometry, material); body.userData.trackId = track.id;
      const halo = new Mesh(geometry, new MeshBasicMaterial({ color: trackColor(track), wireframe: true, transparent: true, opacity: 0.07, depthWrite: false }));
      halo.userData.trackId = track.id;
      const group = new Group(); group.add(body, halo);
      const text = label(track.name, "#d9e8ed"); text.position.y = 1.5; group.add(text);
      scene.add(group);
      objects.set(track.id, { track, group, body, halo, label: text, envelope: 0, pulse: 0 });
    }
    const overlaps = (latest.current.masking ?? []).slice(0, 16).map(pair => {
      const points = new Float32Array(9), geometry = new BufferGeometry();
      geometry.setAttribute("position", new Float32BufferAttribute(points, 3));
      const line = new Line(geometry, new LineBasicMaterial({ color: 0xe0aa61, transparent: true, opacity: 0.45 }));
      line.userData.pair = pair;
      const marker = label("!", "#f6c885", 0.38); marker.userData.pair = pair;
      scene.add(line, marker); return { pair, line, marker };
    });
    const raycaster = new Raycaster(), pointer = new Vector2();
    const ray = (event: PointerEvent) => {
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.set((event.clientX - rect.left) / Math.max(rect.width, 1) * 2 - 1, -(event.clientY - rect.top) / Math.max(rect.height, 1) * 2 + 1);
      raycaster.setFromCamera(pointer, camera);
    };
    let drag: SpatialDrag | null = null;
    const down = (event: PointerEvent) => {
      if (event.button !== 0) return;
      ray(event);
      const hit = raycaster.intersectObjects([...objects.values()].map(o => o.body), false)[0];
      const warning = raycaster.intersectObjects(overlaps.map(o => o.marker), false)[0];
      if (warning && (!hit || warning.distance < hit.distance)) { setPair(warning.object.userData.pair as MaskingPair); return; }
      if (!hit) return;
      const id = hit.object.userData.trackId as string;
      latest.current.onSelect(id);
      if (latest.current.disabled) return;
      const position = objects.get(id)!.group.position;
      const p = latest.current.project.mix.tracks[id];
      const depth = macroValue(latest.current.project, id, "depth"), prominence = macroValue(latest.current.project, id, "prominence");
      const plane = new Plane(new Vector3(0, 0, 1), -position.z), origin = new Vector3();
      if (!raycaster.ray.intersectPlane(plane, origin)) return;
      drag = { id, clientX: event.clientX, clientY: event.clientY, pan: p.pan, prominence, depth, nextPan: p.pan, nextProminence: prominence, nextDepth: depth, axis: null, depthGesture: event.shiftKey, plane, origin };
      renderer.domElement.setPointerCapture(event.pointerId); event.preventDefault();
    };
    const move = (event: PointerEvent) => {
      if (!drag || latest.current.disabled) return;
      const dx = event.clientX - drag.clientX, dy = event.clientY - drag.clientY;
      if (!drag.axis && Math.hypot(dx, dy) < 5) return;
      drag.axis ??= drag.depthGesture ? "depth" : Math.abs(dx) > Math.abs(dy) ? "pan" : "prominence";
      ray(event); const position = new Vector3();
      if (!raycaster.ray.intersectPlane(drag.plane, position)) return;
      if (drag.axis === "pan") drag.nextPan = clamp(drag.pan + (position.x - drag.origin.x) / 4.8, -1, 1);
      if (drag.axis === "prominence") drag.nextProminence = clamp(drag.prominence + (position.y - drag.origin.y) / 4.3);
      if (drag.axis === "depth") drag.nextDepth = clamp(drag.depth + dy / Math.max(160, element.clientHeight * 0.6));
      const n = drag.axis === "pan" ? drag.nextPan : drag.axis === "depth" ? drag.nextDepth : drag.nextProminence;
      setGesture(`${drag.axis.toUpperCase()} · ${Math.round(n * 100)}%`);
    };
    const finish = (event: PointerEvent, cancel = false) => {
      const d = drag; drag = null; setGesture(null);
      if (renderer.domElement.hasPointerCapture(event.pointerId)) renderer.domElement.releasePointerCapture(event.pointerId);
      if (!d?.axis || latest.current.disabled || cancel) return;
      if (d.axis === "pan" && Math.abs(d.nextPan - d.pan) >= 0.005) latest.current.onPan(d.id, d.nextPan);
      if (d.axis === "prominence" && Math.abs(d.nextProminence - d.prominence) >= 0.005) latest.current.onMacro(d.id, "prominence", d.nextProminence);
      if (d.axis === "depth" && Math.abs(d.nextDepth - d.depth) >= 0.005) latest.current.onMacro(d.id, "depth", d.nextDepth);
    };
    const up = (event: PointerEvent) => finish(event);
    const cancel = (event: PointerEvent) => finish(event, true);
    const lost = (event: Event) => { event.preventDefault(); setFailure("A visualização 3D perdeu o contexto gráfico. Use o Canvas; seus parâmetros e áudio foram preservados."); };
    renderer.domElement.addEventListener("pointerdown", down);
    renderer.domElement.addEventListener("pointermove", move);
    renderer.domElement.addEventListener("pointerup", up);
    renderer.domElement.addEventListener("pointercancel", cancel);
    renderer.domElement.addEventListener("webglcontextlost", lost);
    const resize = () => {
      const width = Math.max(1, element.clientWidth), height = Math.max(1, element.clientHeight);
      renderer.setSize(width, height); camera.aspect = width / height; camera.updateProjectionMatrix();
    };
    const resizeObserver = new ResizeObserver(resize); resizeObserver.observe(element); resize();
    let frame = 0, previousTime = 0, disposed = false, intersects = true;
    const render = (time: number) => {
      if (disposed || !intersects || document.hidden) { frame = 0; return; }
      frame = requestAnimationFrame(render);
      const current = latest.current;
      const stressed = current.status.dsp_load > 75;
      const fps = stressed || current.reducedMotion ? 10 : quality === "high" ? 40 : quality === "low" ? 15 : 24;
      if (time - previousTime < 1000 / fps) return;
      const dt = Math.min(0.25, (time - previousTime) / 1000); previousTime = time;
      camera.position.set(Math.sin(view.current.angle) * 14 * view.current.zoom, 6.8 * view.current.zoom, Math.cos(view.current.angle) * 14 * view.current.zoom);
      camera.lookAt(0, 1.2, 0);
      for (const [id, o] of objects) {
        const processing = current.project.mix.tracks[id]; if (!processing) { o.group.visible = false; continue; }
        const prominence = drag?.id === id ? drag.nextProminence : macroValue(current.project, id, "prominence");
        const depth = drag?.id === id ? drag.nextDepth : macroValue(current.project, id, "depth");
        const pan = drag?.id === id ? drag.nextPan : processing.pan;
        o.group.position.set(pan * 4.8, -0.45 + prominence * 4.3, 3 - depth * 6);
        const meter = current.status.playing && !processing.mute ? envelope(current.status.tracks[id]) : 0;
        const rise = Math.max(0, meter - o.envelope);
        o.pulse = Math.max(o.pulse * Math.exp(-dt * 9), rise);
        o.envelope += (meter - o.envelope) * (1 - Math.exp(-dt * 10));
        const motion = current.reducedMotion || stressed ? 0 : Math.min(0.24, o.envelope * 0.18 + o.pulse * 0.2);
        const size = sourceSize(o.track, processing.gain) * (1 + motion);
        const stereo = 0.7 + clamp(o.track.metrics.stereo_width) * processing.width * 0.75;
        const height = 0.8 + clamp(o.track.metrics.spectral_centroid / 8500) * 0.7;
        o.body.scale.set(size * stereo, size * height, size * 0.7);
        o.halo.scale.copy(o.body.scale).multiplyScalar(1.04 + processing.send * 0.8);
        o.halo.visible = !stressed && quality !== "low" && processing.send > 0.002;
        o.halo.material.opacity = 0.025 + processing.send * 0.18;
        o.body.material.opacity = processing.mute ? 0.15 : 0.65 + spectralDensity(o.track) * 0.25;
        o.body.material.emissive.set(current.selected === id ? 0x456c78 : 0x000000);
        o.body.material.emissiveIntensity = current.selected === id ? 0.5 : 0;
        o.label.position.y = size * height + 0.28;
        o.label.visible = quality === "high" || current.selected === id || !current.selected;
      }
      for (const overlap of overlaps) {
        const a = objects.get(overlap.pair.a), b = objects.get(overlap.pair.b);
        overlap.line.visible = overlap.marker.visible = !!a && !!b;
        if (!a || !b) continue;
        const middle = a.group.position.clone().add(b.group.position).multiplyScalar(0.5); middle.y += 0.18;
        overlap.marker.position.copy(middle);
        const attribute = overlap.line.geometry.getAttribute("position");
        [a.group.position, middle, b.group.position].forEach((p, i) => attribute.setXYZ(i, p.x, p.y, p.z));
        attribute.needsUpdate = true; overlap.line.geometry.computeBoundingSphere();
      }
      renderer.render(scene, camera);
    };
    const resume = () => { if (!frame && intersects && !document.hidden && !disposed) frame = requestAnimationFrame(render); };
    const visibility = () => { if (document.hidden) { cancelAnimationFrame(frame); frame = 0; } else resume(); };
    document.addEventListener("visibilitychange", visibility);
    const observer = new IntersectionObserver(entries => { intersects = entries[0]?.isIntersecting ?? false; if (!intersects) { cancelAnimationFrame(frame); frame = 0; } else resume(); });
    observer.observe(element); resume();
    return () => {
      disposed = true; cancelAnimationFrame(frame); resizeObserver.disconnect(); observer.disconnect();
      document.removeEventListener("visibilitychange", visibility);
      renderer.domElement.removeEventListener("pointerdown", down); renderer.domElement.removeEventListener("pointermove", move);
      renderer.domElement.removeEventListener("pointerup", up); renderer.domElement.removeEventListener("pointercancel", cancel);
      renderer.domElement.removeEventListener("webglcontextlost", lost);
      const geometries = new Set<BufferGeometry>();
      scene.traverse(object => {
        if (object instanceof Mesh || object instanceof Line || object instanceof Sprite) {
          if (object.geometry) geometries.add(object.geometry);
          const materials = Array.isArray(object.material) ? object.material : [object.material];
          for (const material of materials) { if ("map" in material && material.map instanceof CanvasTexture) material.map.dispose(); material.dispose(); }
        }
      });
      geometries.forEach(geometry => geometry.dispose());
      renderer.dispose(); renderer.forceContextLoss(); renderer.domElement.remove();
    };
  }, [geometryKey, maskingKey, quality, failure]);

  if (failure) return <div className="vm-fallback"><p role="status">{failure}</p><MixCanvas {...props} /></div>;
  return <section className="visual-mix vm-space-view" aria-label="Mix Space 3D">
    <header className="vm-header"><div><span className="vm-eyebrow">SPATIAL MIXING</span><h2>MIX SPACE 3D</h2></div><p>Volumes derivados do espectro.<br /><b>Profundidade controla DSP.</b></p></header>
    <div className="vm-workspace"><div className="vm-stage-column">
      <div className="vm-stage vm-space-stage"><div className="vm-webgl" ref={host} />
        <div className="vm-camera-tools" aria-label="Câmera 3D"><button type="button" onClick={() => setCameraAngle(a => Math.max(-0.9, a - 0.2))} aria-label="Orbitar câmera para esquerda">↶</button><button type="button" onClick={() => setCameraAngle(a => Math.min(0.9, a + 0.2))} aria-label="Orbitar câmera para direita">↷</button><button type="button" onClick={() => setCameraZoom(z => Math.max(0.7, z - 0.1))} aria-label="Aproximar câmera">+</button><button type="button" onClick={() => setCameraZoom(z => Math.min(1.5, z + 0.1))} aria-label="Afastar câmera">−</button><button type="button" onClick={() => { setCameraAngle(0); setCameraZoom(1); }}>Reset view</button></div>
        <div className="vm-quality-badge">{props.status.dsp_load > 75 ? "VISUAL REDUZIDO · ÁUDIO PRIORITÁRIO" : props.reducedMotion ? "REDUCED MOTION · 10 FPS" : `${quality.toUpperCase()} · ${quality === "high" ? 40 : quality === "low" ? 15 : 24} FPS MAX`}</div>
        {gesture ? <div className="vm-gesture" role="status">{gesture}<small>Solte para aplicar · Undo disponível.</small></div> : null}
        <MaskingDetails pair={pair} project={props.project} disabled={props.disabled} onMasking={props.onMasking} onClose={() => setPair(null)} />
      </div>
      <p className="vm-help">X: pan · Y: prominence · Shift + arraste para cima: aproximar (depth). Um eixo por gesto. Os controles laterais oferecem edição por teclado.</p>
      <MaskingList project={props.project} masking={props.masking} selectedPair={pair ? pairKey(pair) : null} onSelectPair={setPair} />
      <div className="vm-legend"><span>TAMANHO = loudness da fonte + gain</span><span>LARGURA = mid/side</span><span>HALO = send</span><span>PULSO = meter</span><span className="vm-frequency-gradient">GRAVES → AGUDOS</span></div>
    </div><VisualMixControls {...props} /></div>
  </section>;
}
