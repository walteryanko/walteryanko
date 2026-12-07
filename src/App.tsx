import {StudioHint} from './StudioTools';
import {CommandCenter,useCommandHost,useCommandScope,shortcutTitle} from './commands-react';
import {ToolButton} from "./StudioTools";
import {AudioWaveform, ClipboardList, LayoutPanelTop, PanelBottom, PanelLeft, PanelRight, Flag, Layers3, Disc3, SlidersVertical} from "lucide-react";
import {importExtensions, isAudioPath} from "./import-formats";
import DawWorkspace from "./DawWorkspace";
import EventEditor from "./EventEditor";
import ConsolePanel from "./ConsolePanel";
import PerformancePanel from "./PerformancePanel";
import { ColorNavigation, ProjectSidebar, TrackSymbol } from "./ColorWorkspace";
import { readRecentProjects, rememberProject } from "./color-engine";
import { trackColor } from "./color-engine";
import { useState, useEffect, useRef, useCallback, lazy, Suspense } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Activity,
  AudioLines,
  Check,
  ChevronRight,
  Download,
  FilePlus,
  FolderOpen,
  Headphones,
  History,
  Import,
  Info,
  LoaderCircle,
  Lock,
  MessageSquare,
  Pause,
  Play,
  Plus,
  Redo2,
  Repeat2,
  Save,
  Send,
  Settings2,
  ShieldCheck,
  SkipBack,
  SlidersHorizontal,
  Sparkles,
  Square,
  Undo2,
  WandSparkles,
  X,
} from "lucide-react";
import { api, action, native } from "./api";
import { Control, Meter, Waveform } from "./components";
import Inspector from "./Inspector";
import MixPlanPanel from "./MixPlanPanel";
import MasterWorkspace from "./MasterWorkspace";
import VocalStudio from "./VocalStudio";
import { Workspace, WorkspaceMenu } from "./Workspace";
import { loadLayout, saveLayout, openPanel, togglePanel, presetLayout, LAYOUT_STORAGE_KEY, PANEL_IDS, type PanelId, type LayoutState } from "./workspace-layout";
import SeparationPanel from "./SeparationPanel";
import FullAutoPanel from "./FullAutoPanel";
import DiagnosticsPanel from "./DiagnosticsPanel";
import MixCanvas from "./MixCanvas";
import SpectrumLab from "./SpectrumLab";
import type { VisualMixProps } from "./visual-mix";
const MixSpace = lazy(() => import("./MixSpace"));
import {
  clock, projectDuration, statusPollInterval,
  fmt,
  type Session,
  type Settings,
  type Status,
  type Action,
} from "./types";
const emptyStatus: Status = {
  playing: false,
  position: 0,
  peak: -120,
  rms: -120,
  headroom: 120,
  clipping: false,
  dsp_load: 0,
  tracks: {},
  reduction: {},
  error: null,
  device: "Saída padrão do Windows",
  sample_rate: 48000,
  loop_enabled: false,
};
const emptySettings: Settings = {
  model: "gpt-4.1-mini",
  enabled: false,
  key_configured: false,
  version: "1.0.0-dev.9",
  visual_quality: "medium", analyzer_fps: 12, reduced_motion: false,
  autosave_seconds: 30, buffer_frames: 0, output_device: "",
  audio_local: true,
};
const styles = [
  ["NATURAL", "Transparente e dinâmico"],
  ["MODERN", "Controle e definição"],
  ["WARM", "Harmônicos suaves"],
  ["PUNCHY", "Ataque e impacto"],
  ["WIDE", "Campo estéreo amplo"],
  ["INTIMATE", "Voz próxima e ambiente discreto"],
];
const busyLabels: Record<string, string> = {
  master_analyze: "Analisando programa completo · LUFS · True peak · Mix Doctor",
  master_propose: "Preparando Master Plan · Validando DSP · Medindo antes/depois",
  master_export: "Exportando master · Dither quando selecionado · Medindo WAV final",
  master_reference_load: "Carregando referência local · Medindo loudness e espectro",
  section_candidates: "Analisando estrutura · Preparando regiões candidatas para revisão",
  full_auto_start: "Full Auto · Etapas salvas no projeto",
  full_auto_resume: "Retomando Full Auto · Sem repetir etapas concluídas",
  full_automix: "Full Automix · Acompanhe as etapas na janela",
  macro: "Aplicando macro manual · Validando DSP · Salvando versão",
  music_analysis: "Analisando a mix atual · BPM · Tonalidade · Regiões estimadas",
  detect_sections: "Adicionando regiões estimadas para revisão",
  export_stems: "Renderizando stems processadas",
  separate_song: "Separação local · Acompanhe o progresso na janela",
  import: "Importando · Decodificando · Analisando stems",
  local_mix: "Gain staging · EQ · Dinâmica · Headroom · Medição A/B",
  ai: "AI Mix Engineer · Aguardando proposta validada",
  command: "Interpretando intenção · Medindo proposta A/B",
  edit_plan: "Validando todas as ações · Medindo A/B",
  export: "Renderizando WAV com o DSP da reprodução",
  open: "Verificando fontes · Restaurando mix e versões",
  analyze: "Calculando métricas locais e relações espectrais",
};
export default function App() {
  const [clipIndex,setClipIndex]=useState(0);
  const [transportVisible,setTransportVisible]=useState(true);
  const [session, setSession] = useState<Session | null>(null),
    [status, setStatus] = useState<Status>(emptyStatus),
    [settings, setSettings] = useState<Settings>(emptySettings),
    [busy, setBusy] = useState(""),
    [error, setError] = useState(""),
    [notice, setNotice] = useState("");
  const [modal, setModal] = useState(""),
    [selected, setSelected] = useState<string | null>(null),
    [engineerTab, setEngineerTab] = useState("auto"),
    [style, setStyle] = useState("NATURAL"),
    [direction, setDirection] = useState(""),
    [command, setCommand] = useState(""),
    [messagesTab, setMessagesTab] = useState("chat"),
    [dragging, setDragging] = useState(false),
    [lowVisual, setLowVisual] = useState(false),
    [view, setView] = useState("arrange"),
    [settingsTab, setSettingsTab] = useState("AI"),
    [preferences, setPreferences] = useState<Settings>(emptySettings),
    [devices, setDevices] = useState<string[]>([]),
    [zoom, setZoom] = useState(1),
    [pendingSong, setPendingSong] = useState<string | null>(null),
    [pendingImports, setPendingImports] = useState<string[]>([]),
    [ignoredMasking, setIgnoredMasking] = useState<string[]>([]);
  const [projectName, setProjectName] = useState("Minha música"),
    [parent, setParent] = useState(""),
    [sampleRate, setSampleRate] = useState(48000),
    [key, setKey] = useState(""),
    [model, setModel] = useState("gpt-4.1-mini"),
    [online, setOnline] = useState(false),
    [editJSON, setEditJSON] = useState(""),
    [regionName, setRegionName] = useState("Refrão"),
    [regionId, setRegionId] = useState<string | null>(null),
    [regionStart, setRegionStart] = useState(0),
    [regionEnd, setRegionEnd] = useState(0),
    [exportPath, setExportPath] = useState(""),
    [exportMode, setExportMode] = useState("master"),
    [exportFormat, setExportFormat] = useState("pcm24"),
    [exportDither, setExportDither] = useState(true),
    [exportReportPath, setExportReportPath] = useState("");
  const [layout, setLayout] = useState<LayoutState>(() => {try{return localStorage.getItem(LAYOUT_STORAGE_KEY)?loadLayout():presetLayout("project");}catch{return presetLayout("project");}});
  const [projectSidebar,setProjectSidebar] = useState(false);
  const [recents,setRecents] = useState(readRecentProjects);
  useEffect(()=>{if(session?.path&&session.project.name) setRecents(rememberProject({path:session.path,name:session.project.name}));},[session?.path,session?.project.name]);
  const [intentExpanded, setIntentExpanded] = useState(true);
  const [sectionCandidates,setSectionCandidates] = useState<{id:string;name:string;start:number;end:number;confidence:string;reason:string}[]>([]);
  const setInspector = (open: boolean) => setLayout(current => open ? openPanel(current, "inspector") : {...current, panels: {...current.panels, inspector: {...current.panels.inspector, open: false}}});
  const showPlan = () => { setLayout(current => openPanel(current, "plan")); setMessagesTab("chat"); };
  const mixLayoutBeforeMaster = useRef<LayoutState | null>(null);
  const focusMaster = () => {
    if (view !== "master") mixLayoutBeforeMaster.current = layout;
    setView("master");
    setLayout(current => ({...current, panels: Object.fromEntries(Object.entries(current.panels).map(([id,panel])=>[id,{...panel,open:false}])) as LayoutState["panels"]}));
  };
  const navigateView = (id: string) => {
    if (id === "master") { focusMaster(); return; }
    if (id === "vocals") {
      setView("vocals");
      setLayout(current => ({...current,panels:Object.fromEntries(Object.entries(current.panels).map(([key,panel])=>[key,{...panel,open:false}])) as LayoutState["panels"]}));
      return;
    }
    if (["compose","record","generate"].includes(id)) id="arrange";
    if (id === "mixer") { setLayout(current => togglePanel(current, "mixer")); return; }
    if (["master","vocals"].includes(view) && mixLayoutBeforeMaster.current) {
      setLayout(mixLayoutBeforeMaster.current); mixLayoutBeforeMaster.current = null;
    }
    setView(id);
  };
  useEffect(() => { const timer = setTimeout(() => saveLayout(layout), 250); return () => clearTimeout(timer); }, [layout]);
  const modalRef = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!modal) return;
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const frame = requestAnimationFrame(() => {
      const dialog = modalRef.current;
      (dialog?.querySelector<HTMLElement>('textarea:not([disabled]),input:not([disabled]),select:not([disabled]),button:not([disabled])') ?? dialog)?.focus();
    });
    return () => { cancelAnimationFrame(frame); if (previous?.isConnected) previous.focus({preventScroll:true}); };
  }, [modal]);
  const [job, setJob] = useState<{active:boolean;operation:string;processed:number;total:number|null;unit:string;cancel_requested:boolean}|null>(null);
  useEffect(() => {
    if (!busy || !native) { setJob(null); return; }
    let alive=true, pending=false;
    const timer=setInterval(()=>{ if(pending)return; pending=true; api<typeof job>("job_status").then(j=>{if(alive)setJob(j);}).catch(()=>{}).finally(()=>{pending=false;}); },300);
    return ()=>{alive=false;clearInterval(timer);};
  },[busy]);
  const ref = useRef({ session, busy, status });
  ref.current = { session, busy, status };
  const transcript = useRef<HTMLDivElement>(null);
  const transportIntent=useRef<{playing:boolean;issued:number}|null>(null);
  const call = useCallback(
    async (op: string, data: unknown = {}, quiet = false) => {
      if (!quiet && ref.current.busy) return null;
      if (!quiet) {
        setError("");
        ref.current.busy = busyLabels[op] || "Atualizando projeto";
        setBusy(ref.current.busy);
      }
      const transportAction=op==='transport'?(data as {action?:string}).action:undefined;
      if(transportAction&&['play','pause','stop'].includes(transportAction)){
        const playing=transportAction==='play';transportIntent.current={playing,issued:performance.now()};
        ref.current.status={...ref.current.status,playing};setStatus(current=>({...current,playing}));
      }
      try {
        const result = await api<any>(op, data);
        if (result?.project) {
          setSession(result);
          if (result.warnings?.length) setNotice(result.warnings.join("\n"));
        }
        return result;
      } catch (err) {
        if(transportAction)transportIntent.current=null;
        setError(err instanceof Error ? err.message : String(err));
        return null;
      } finally {
        if (!quiet) { ref.current.busy = ""; setBusy(""); }
      }
    },
    [],
  );
  useEffect(() => {
    api<Settings>("settings")
      .then((s) => {
        setSettings(s);
        setModel(s.model);
        setOnline(s.enabled);
        setPreferences(s);
      })
      .catch(() => {});
    api<Session | null>("session")
      .then((s) => setSession(s))
      .catch(() => {});
  }, []);
  useEffect(() => {
    let inflight = false, alive = true;
    const timer = setInterval(
      () => {
        if (inflight) return;
        inflight = true;
        api<Status>("status")
          .then((s) => { if (alive) {
            const intent=transportIntent.current;
            if(intent&&s.playing!==intent.playing&&performance.now()-intent.issued<1000)s={...s,playing:intent.playing};else transportIntent.current=null;
            ref.current.status=s;setStatus(s);
          } })
          .catch(() => {})
          .finally(() => {
            inflight = false;
          });
      },
      statusPollInterval(lowVisual, settings.analyzer_fps ?? 12),
    );
    return () => { alive = false; clearInterval(timer); };
  }, [lowVisual, settings.analyzer_fps]);
  useEffect(() => {
    const timer = setInterval(() => {
      if (ref.current.session && !ref.current.busy) call("save", {}, true);
    }, Math.max(10, settings.autosave_seconds ?? 30) * 1000);
    return () => clearInterval(timer);
  }, [call, settings.autosave_seconds]);
  useEffect(() => {
    if (!native) return;
    let off: (() => void) | undefined, alive = true;
    getCurrentWindow()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter") setDragging(true);
        if (event.payload.type === "leave") setDragging(false);
        if (event.payload.type === "drop") {
          setDragging(false);
          if (ref.current.busy) return;
          if (!ref.current.session) {
            const paths = event.payload.paths;
            if (paths.length === 1 && isAudioPath(paths[0])) {
              setPendingSong(paths[0]); setModal("full");
            } else { setPendingImports(paths); setModal("new"); }
            return;
          }
          call("import", { paths: event.payload.paths });
        }
      })
      .then((f) => { if (alive) off = f; else f(); });
    return () => { alive = false; off?.(); };
  }, [call]);
  const hiddenZones=useRef<Record<string,PanelId[]>>({});
  const toggleZone=(dock:'left'|'right'|'bottom')=>setLayout(current=>{
    const visible=PANEL_IDS.filter(id=>current.panels[id].open&&current.panels[id].placement===dock);
    if(visible.length){hiddenZones.current[dock]=visible;return {...current,panels:Object.fromEntries(Object.entries(current.panels).map(([id,p])=>[id,p.placement===dock?{...p,open:false}:p])) as LayoutState['panels']};}
    return (hiddenZones.current[dock]??[dock==='left'?'inspector':dock==='right'?'engineer':'editor']).reduce((next,id)=>openPanel(next,id,dock),current);
  });
  const cycleLower=(direction:number)=>setLayout(current=>{const ids=PANEL_IDS.filter(id=>current.panels[id].open&&current.panels[id].placement==='bottom');if(ids.length<2)return current;const i=ids.indexOf(current.active.bottom!);return openPanel(current,ids[(i+direction+ids.length)%ids.length]);});
  useCommandHost();
  useCommandScope({'file.new':()=>setModal('new'),'file.open':()=>openProject()},()=>!modal&&!ref.current.busy,0);

  useCommandScope({
    'file.save':()=>call('save').then(r=>{if(r)setNotice('Projeto salvo.');}),
    'edit.undo':()=>call('undo'), 'edit.redo':()=>call('redo'),
    'transport.toggle':()=>call('transport',{action:ref.current.status.playing?'pause':'play'},true),
    'transport.play':()=>call('transport',{action:'play'},true),
    'transport.stop':()=>call('transport',{action:'stop'},true),
    'transport.start':()=>call('transport',{action:'seek',seconds:0},true),
    'transport.cycle':()=>call('transport',{action:'loop',enabled:!ref.current.status.loop_enabled,start:ref.current.session?.project.loop_start??0,end:ref.current.session?.project.loop_end||Math.max(0,...(ref.current.session?.project.tracks.map(t=>t.duration)??[]))},true),
    'transport.left':()=>call('transport',{action:'seek',seconds:ref.current.session?.project.loop_start??0},true),
    'transport.right':()=>call('transport',{action:'seek',seconds:ref.current.session?.project.loop_end??0},true),
    'view.mixer':()=>setLayout(current=>togglePanel(current,'mixer')),
    'view.engineer':()=>setLayout(current=>togglePanel(current,'engineer')),
    'view.plan':()=>setLayout(current=>togglePanel(current,'plan')),
    'view.transport':()=>setTransportVisible(v=>!v),
    'view.left':()=>toggleZone('left'),'view.right':()=>toggleZone('right'),'view.lower':()=>toggleZone('bottom'),
    'view.nextTab':()=>cycleLower(1),'view.previousTab':()=>cycleLower(-1),
    'file.importAudio':()=>importFiles(false),
    'transport.forward':()=>call('transport',{action:'seek',seconds:Math.min(ref.current.session?projectDuration(ref.current.session.project):0,ref.current.status.position+1)},true),
    'transport.rewind':()=>call('transport',{action:'seek',seconds:Math.max(0,ref.current.status.position-1)},true),

  },()=>!modal&&!ref.current.busy&&!!ref.current.session,0);
  useEffect(() => {
    if (messagesTab === "chat")
      transcript.current?.scrollTo({
        top: transcript.current.scrollHeight,
        behavior: "smooth",
      });
  }, [session?.project.messages.length, messagesTab]);
  useEffect(() => {
    if (status.dsp_load > 75) setLowVisual(true);
  }, [status.dsp_load]);
  const p = session?.project,
    tracks = p?.tracks ?? [],
    duration = p ? projectDuration(p) : 0,
    track = tracks.find((t) => t.id === selected),
    processing = track ? p?.mix.tracks[track.id] : null,
    ready = !!p,
    aiReady = settings.enabled && settings.key_configured,
    proposal = session?.proposal;
  const openedPlan = useRef<string | null>(null);
  useEffect(() => {
    const id = proposal?.plan.plan_id;
    if (id && openedPlan.current !== id) { openedPlan.current = id; setLayout(current => openPanel(current, "plan")); setIntentExpanded(false); }
  }, [proposal?.plan.plan_id]);
  const restoredProject = useRef<string | null>(null);
  useEffect(() => {
    if (!session || restoredProject.current === session.project.id) return;
    restoredProject.current = session.project.id;
    setIgnoredMasking([]);
    setSectionCandidates([]);
    const saved = session.ui_state;
    setView(saved?.mode && ["timeline","spectrum","canvas","space","master","vocals","arrange"].includes(saved.mode) ? saved.mode : "arrange");
    setZoom(saved?.zoom && [1,2,4,8].includes(saved.zoom) ? saved.zoom : 1);
    const id = saved?.selected_track ?? session.project.selected_track;
    setSelected(id && session.project.tracks.some(t => t.id === id) ? id : null);
  }, [session?.project.id]);
  useEffect(() => {
    if (!p || busy) return;
    const timer = setTimeout(() => { void api("ui_state", {selected_track: selected, mode: view, zoom}).catch(() => {}); }, 500);
    return () => clearTimeout(timer);
  }, [p?.id, selected, view, zoom, busy]);
  const selectTrack = (id: string) => {
    if(id!==selected)setClipIndex(0);
    setSelected(id);
    setInspector(true);
  };
  const importFiles = async (folder = false) => {
    try {
      const files = await open({
        multiple: !folder,
        directory: folder,
        filters: folder
          ? undefined
          : [
              {
                name: "Audio stems",
                extensions: importExtensions,
              },
            ],
      });
      if (files)
        await call("import", {
          paths: Array.isArray(files) ? files : [files],
          folder,
        });
    } catch (e) {
      setError(String(e));
    }
  };
  const openProject = async () => {
    try {
      const file = await open({
        multiple: false,
        filters: [{ name: "StemPilot project.json", extensions: ["json"] }],
      });
      if (typeof file === "string") await call("open", { path: file });
    } catch (e) {
      setError(String(e));
    }
  };
  const change = (actions: Action[]) =>
    call("manual", { name: `Manual · ${track?.name ?? "Mixer"}`, actions });
  const autoMix = async (remote: boolean) => {
    const result = await call(
      remote ? "ai" : "local_mix",
      remote
        ? { mode: "auto", text: `${style}. ${direction}` }
        : { style, direction },
    );
    if (result?.proposal) showPlan();
  };
  const send = async () => {
    if (!command.trim()) return;
    const text = command;
    setCommand("");
    const result = await call(
      aiReady ? "ai" : "command",
      aiReady ? { mode: "command", text } : { text },
    );
    if (result?.proposal) showPlan();
    else { setMessagesTab("chat"); setIntentExpanded(false); }
  };
  const compare = (mode: string) =>
    call("compare", { mode }, mode === "current" || mode === "proposal");
  const analyzeMode = async (mode: string) => {
    await call(
      aiReady ? "ai" : mode,
      aiReady
        ? {
            mode,
            text: mode === "explain" ? "O que você fez na mix atual?" : "",
          }
        : {},
    );
    setMessagesTab("chat");
  };
  const applyMacro = async (id: string, name: string, value: number) => {
    const result = await call("macro", {id, name, value, apply: true});
    if (result?.project) setMessagesTab("chat");
  };
  const visualProps: VisualMixProps | null = p ? {
    project: p, status, selected, onSelect: id => {setSelected(id); setInspector(false);}, disabled: !!busy,
    quality: lowVisual ? "low" : settings.visual_quality === "medium" || !settings.visual_quality ? "balanced" : settings.visual_quality,
    reducedMotion: settings.reduced_motion, masking: session?.masking?.filter(pair => !ignoredMasking.includes(`${pair.a}:${pair.b}:${pair.region.join("-")}`)),
    onPan: (id, value) => { void change([action(id, "pan", "pan", value)]); },
    onMacro: (id, name, value) => { void applyMacro(id, name, value); },
    onToggle: (id, key) => { void change([action(id, "gain", key, p.mix.tracks[id][key] ? 0 : 1)]); },
    onMasking: (operation, pair) => {
      if (operation === "ignore") { setIgnoredMasking(items => [...items, `${pair.a}:${pair.b}:${pair.region.join("-")}`]); return; }
      if (operation === "listen") void call("masking_listen", {ids: [pair.a, pair.b]});
      else if (operation === "preview") { void call("masking_preview", {a: pair.a, b: pair.b}); showPlan(); }
    },
  } : null;
  const showSettings = (tab = "AI") => {
    setKey(""); setPreferences(settings); setSettingsTab(tab); setModal("settings");
    void api<{devices: string[]}>("output_devices").then(result => setDevices(result.devices)).catch(() => {});
  };
  const inspectorPanel = <>
            {track && processing ? (
              <Inspector
                key={track.id}
                track={track}
                p={processing}
                sr={p!.sample_rate}
                tracks={tracks}
                reduction={status.reduction[track.id] ?? 0}
                busy={!!busy}
                onClose={() => setInspector(false)}
                onActions={change}
                onRole={(role) => call("role", { id: track.id, role })}
                macroValues={p?.mix.macro_values?.[track.id]}
                proposalId={proposal?.plan.plan_id}
                onMacro={(name, value) => void applyMacro(track.id, name, value)}
              />
            ) : <div className="panel-empty"><SlidersHorizontal/><h3>Inspector da track</h3><p>Selecione uma track na timeline ou no mixer para abrir EQ, dinâmica e espaço.</p></div>}
  </>;
  const mixerPanel = (
<section className="mixer">
            {session && <ConsolePanel session={session} status={status} busy={!!busy} onCall={call} selectedTrack={selected} onSelect={id=>{setSelected(id);setClipIndex(0);}}/>}
            <div className="pane-title">
              <span>
                <SlidersHorizontal size={13} /> MIXER
              </span>
              <small>GAIN → EQ → COMP → SAT → PAN → SEND → BUS → MASTER</small>
            </div>
            <div className="mixer-strips">
              {tracks.map((t) => {
                const fx = p!.mix.tracks[t.id];
                const output = p?.mix.console?.channels[t.id]?.output ?? p?.mix.routing?.[t.id] ?? "music_bus";
                return (
                  <div
                    className={`strip ${t.id === selected ? "selected" : ""}`}
                    key={t.id}
                    style={
                      {
                        "--track-color": trackColor(t),
                      } as React.CSSProperties
                    }
                  >
                    <button
                      className="strip-name"
                      onClick={() => selectTrack(t.id)}
                      title={t.name}
                    >
                      <TrackSymbol role={t.role}/>{t.name}
                    </button>
                    <div className="strip-main">
                      <Control
                        label={`${t.name} gain`}
                        value={fx.gain}
                        min={-60}
                        max={12}
                        unit="dB"
                        disabled={!!busy}
                        onCommit={(v) =>
                          change([action(t.id, "gain", "gain", v)])
                        }
                      />
                      <Meter vertical db={status.tracks[t.id] ?? -120} />
                    </div>
                    <Control
                      label="Pan"
                      value={fx.pan}
                      min={-1}
                      max={1}
                      step={0.01}
                      disabled={!!busy}
                      onCommit={(v) => change([action(t.id, "pan", "pan", v)])}
                    />
                    <Control key={`prominence-${proposal?.plan.plan_id ?? "current"}`} label="Prominence" value={p?.mix.macro_values?.[t.id]?.prominence ?? .5} min={0} max={1} step={.01} disabled={!!busy} onCommit={v => void applyMacro(t.id, "prominence", v)}/>
                    <small className="strip-routing">{p?.mix.console?.buses[output]?.name ?? output.replaceAll("_", " ")}</small>
                    <div className="strip-foot">
                      <button
                        className={fx.mute ? "muted-btn" : ""}
                        onClick={() =>
                          change([
                            action(t.id, "gain", "mute", fx.mute ? 0 : 1),
                          ])
                        }
                      >
                        M
                      </button>
                      <button
                        className={fx.solo ? "solo" : ""}
                        onClick={() =>
                          change([
                            action(t.id, "gain", "solo", fx.solo ? 0 : 1),
                          ])
                        }
                      >
                        S
                      </button>
                      <button
                        onClick={() => selectTrack(t.id)}
                        className={
                          fx.eq.some((e) => e.enabled) ||
                          fx.compressor.enabled ||
                          fx.saturation.mix > 0
                            ? "fx-on"
                            : ""
                        }
                      >
                        FX
                      </button>
                    </div>
                  </div>
                );
              })}
              {ready && Object.entries(p?.mix.buses ?? {}).map(([id, bus]) => <div className="strip bus-strip" key={id}>
                <strong>{id.replaceAll("_", " ").toUpperCase()}</strong>
                <small>{tracks.filter(t => (p?.mix.console?.channels[t.id]?.output ?? p?.mix.routing?.[t.id] ?? "music_bus") === id).length} faixas diretas</small>
                <Control label="Bus gain" value={bus.gain} min={-60} max={12} unit="dB" disabled={!!busy} onCommit={gain => void call("manual_bus", {id, gain, mute: bus.mute})}/>
                <button className={bus.mute ? "muted-btn" : ""} disabled={!!busy} onClick={() => call("manual_bus", {id, gain: bus.gain, mute: !bus.mute})}>MUTE BUS</button>
              </div>)}
              {!ready && (
                <div className="mixer-empty">
                  <AudioLines size={21} />
                  <span>Seus canais aparecerão aqui</span>
                </div>
              )}
              <div
                className={`master-strip ${status.clipping ? "is-clipping" : ""}`}
              >
                <strong>
                  MASTER <span>{status.clipping ? "CLIP" : "STEREO"}</span>
                </strong>
                <Meter db={status.peak} />
                <div className="master-values">
                  <span>
                    PEAK
                    <b>
                      {fmt(status.peak)} <small>dBFS</small>
                    </b>
                  </span>
                  <span>
                    HEADROOM
                    <b>
                      {fmt(status.headroom)} <small>dB</small>
                    </b>
                  </span>
                </div>
                {p && (
                  <Control
                    label="Master gain"
                    value={p.mix.master}
                    min={-60}
                    max={12}
                    unit="dB"
                    disabled={!!busy}
                    onCommit={(v) =>
                      change([action("master", "master", "gain", v)])
                    }
                  />
                )}
                <div className="master-bottom">
                  <span>RMS {fmt(status.rms)} dBFS</span>
                  <button onClick={() => setModal("reverb")} disabled={!p}>
                    Reverb bus
                  </button>
                </div>
                <small className="hint">
                  Loudness ≈ {fmt(status.rms - 0.691)} · proxy, não LUFS
                </small>
              </div>
            </div>
          </section>
  );
  const engineerPanel = (
        <aside className="engineer"><div className="engineer-scroll" ref={transcript}>
          <div className="engineer-heading">
            <div className="ai-glyph">
              <Sparkles size={18} />
            </div>
            <div>
              <h2>AI MIX ENGINEER</h2>
              <span className={aiReady ? "online" : "offline"}>
                <i />
                {aiReady ? "AI ONLINE · READY" : "AI ONLINE · OFFLINE"}
              </span>
            </div>
            <button
              className="icon"
              onClick={() => showSettings()}
              title="Configurar IA"
            >
              <Settings2 size={16} />
            </button>
          </div>
          <div className="engineer-modes">
            {[
              ["auto", "Auto Mix"],
              ["command", "Command"],
              ["critic", "Critic"],
              ["suggestions", "Suggest"],
              ["explain", "Explain"],
            ].map(([id, label]) => (
              <button
                key={id}
                className={engineerTab === id ? "selected" : ""}
                onClick={() => {setEngineerTab(id); setIntentExpanded(true); if (id === "suggestions") setMessagesTab("suggestions");}}
              >
                {label}
              </button>
            ))}
          </div>
          <details className="intent-disclosure" open={intentExpanded} onToggle={e => setIntentExpanded(e.currentTarget.open)}><summary>Preparar uma nova decisão <span>{intentExpanded ? "Recolher" : "Abrir"}</span></summary><div className="intent-panel">
            {engineerTab === "auto" ? (
              <>
                <label className="eyebrow">DIREÇÃO DA MIX</label>
                <div className="style-options">
                  {styles.map(([id, tip]) => (
                    <button
                      className={style === id ? "selected" : ""}
                      onClick={() => setStyle(id)}
                      key={id}
                      title={tip}
                    >
                      {id}
                    </button>
                  ))}
                </div>
                <textarea
                  value={direction}
                  onChange={(e) => setDirection(e.target.value)}
                  placeholder="Direção opcional: vocal presente, baixo agressivo…"
                  rows={2}
                />
                <button
                  className="auto-button"
                  disabled={!ready || !!busy}
                  onClick={() => autoMix(aiReady)}
                >
                  <WandSparkles size={17} />
                  {aiReady ? "AUTO MIX WITH AI" : "LOCAL MIX"}
                  <ChevronRight size={15} />
                </button>
                <p className="privacy-note">
                  <Lock size={11} />
                  {aiReady
                    ? "Apenas comando, papéis, métricas e parâmetros vão para a API. Uso cobrado pelo provider."
                    : "Sem API: regras locais determinísticas, sem modelo remoto."}
                </p>
                {aiReady && (
                  <button
                    className="text-button"
                    onClick={() => autoMix(false)}
                    disabled={!ready || !!busy}
                  >
                    Usar LOCAL MIX sem API
                  </button>
                )}
              </>
            ) : engineerTab === "command" ? (
              <>
                <h3>Qual é a intenção musical?</h3>
                <StudioHint label="Validar proposta" text="Os parâmetros passam por validação antes de chegar ao DSP."/>
                <div className="example-commands">
                  {[
                    "traz o vocal mais pra frente",
                    "baixo mais agressivo",
                    "abre os backs",
                  ].map((text) => (
                    <button key={text} onClick={() => setCommand(text)}>
                      {text}
                    </button>
                  ))}
                </div>
              </>
            ) : engineerTab === "critic" ? (
              <>
                <h3>Ouça. Questione. Compare.</h3>
                <StudioHint label="Análise da mix" text="Examina as pistas originais para localizar sobreposição espectral."/>
                <button
                  className="wide"
                  onClick={() => analyzeMode("critic")}
                  disabled={!ready || !!busy}
                >
                  <Activity size={15} /> Analyze mix
                </button>
              </>
            ) : engineerTab === "suggestions" ? (
              <><h3>Possibilidades para ouvir.</h3><StudioHint label="Sugestões locais" text="Prepare e ouça a proposta de ajuste."/><button className="wide" onClick={() => {setMessagesTab("suggestions"); void call("analyze");}} disabled={!ready || !!busy}><Sparkles size={15}/> Atualizar sugestões locais</button></>
            ) : (
              <>
                <h3>Decisões transparentes.</h3>
                <StudioHint label="Histórico das decisões" text="Consulte a pista, o parâmetro e o motivo de cada mudança."/>
                <button
                  className="wide"
                  onClick={() => analyzeMode("explain")}
                  disabled={!ready || !!busy}
                >
                  <MessageSquare size={15} /> O que você fez?
                </button>
              </>
            )}
          </div>
          </details><div className="results-tabs">
            <button
              className="plan-launch"
              onClick={() => showPlan()}
            >
              Mix Plan ↗ {proposal && <b>{proposal.plan.actions.length}</b>}
            </button>
            <button
              className={messagesTab === "suggestions" ? "selected" : ""}
              onClick={() => setMessagesTab("suggestions")}
            >
              Suggestions
            </button>
            <button
              className={messagesTab === "chat" ? "selected" : ""}
              onClick={() => setMessagesTab("chat")}
            >
              Histórico
            </button>
          </div>
          <div className="engineer-content">
            {busy && (
              <div className="busy-card">
                <LoaderCircle className="spin" size={18} />
                <span>
                  {busy}
                  <small>O áudio original permanece intacto.</small>
                </span>
              </div>
            )}
            {messagesTab === "suggestions" ? (
              <div className="suggestions">
                {session?.suggestions.length ? (
                  session.suggestions.map((s, i) => (
                    <article key={i}>
                      <div>
                        <Sparkles size={14} />
                        <small>{s.confidence}</small>
                      </div>
                      <h3>{s.title}</h3>
                      <p>{s.detail}</p>
                      <button
                        disabled={!!busy}
                        onClick={async () => {
                          await call("edit_plan", { plan: s.plan });
                          showPlan();
                        }}
                      >
                        Prepare solution <ChevronRight size={13} />
                      </button>
                    </article>
                  ))
                ) : (
                  <div className="awaiting">
                    <Activity />
                    <p>
                      Nenhum candidato evidente neste resumo espectral. Isso não
                      confirma que a mix está pronta.
                    </p>
                  </div>
                )}
              </div>
            ) : (
              <div className="messages">
                {p?.messages.length ? (
                  p.messages.map((m, i) => (
                    <article
                      key={i}
                      className={m.who === "user" ? "user-message" : ""}
                    >
                      <small>
                        {m.who === "user" ? "PRODUTOR" : "MIX ENGINEER"} ·{" "}
                        {new Date(m.at * 1000).toLocaleTimeString("pt-BR", {
                          hour: "2-digit",
                          minute: "2-digit",
                        })}
                      </small>
                      <p>{m.text}</p>
                    </article>
                  ))
                ) : (
                  <StudioHint label="Histórico do projeto" text="As propostas e explicações ficam salvas no projeto."/>
                )}
              </div>
            )}
          </div>
          </div><form
            className="command-input"
            onSubmit={(e) => {
              e.preventDefault();
              send();
            }}
          >
            <textarea
              aria-label="Comando de mixagem"
              value={command}
              maxLength={4000}
              onChange={(e) => setCommand(e.target.value)}
              placeholder="traz o vocal mais pra frente e coloca um pouco mais de reverb"
              rows={2}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  send();
                }
              }}
            />
            <button
              type="submit"
              className="send"
              aria-label="Enviar comando"
              disabled={!ready || !!busy || !command.trim()}
            >
              <Send size={16} />
            </button>
            <small>
              {aiReady
                ? `OpenAI · ${settings.model}`
                : "LOCAL MIX · comandos por regras"}{" "}
              <span>↵ enviar</span>
            </small>
          </form>
        </aside>
  );
  return (
    <div className={`studio notebook-studio ${!p ? "is-welcome" : ""} ${lowVisual ? "low-visual" : ""} ${settings.reduced_motion ? "reduced-motion" : ""}`}>
      <header className="topbar">
        <div className="brand">
          <img className="brand-mark" src="/brand/ycs-mark.png" alt="" width={44} height={44} />
          <div>
            <strong>
              YCS <span>MUSIC DAW</span>
            </strong>

          </div>

        </div>
        <ColorNavigation active={modal==="separation"?"separation":modal==="export"?"export":projectSidebar?"project":view==="vocals"?"vocals":view==="master"?"master":view==="spectrum"?"spectrum":view==="arrange"?"arrange":"timeline"}
          busy={!!busy} ready={ready} onSelect={id=>{
            if(id==="project"){setProjectSidebar(v=>!v);return;}
            if(id==="separation"){setModal("separation");return;}
            if(id==="ai"){setLayout(current=>openPanel(current,"engineer"));return;}
            if(id==="export"){setSampleRate(p?.sample_rate??48000);setExportPath("");setExportReportPath("");setExportMode("master");setModal("export");return;}
            navigateView(id);
          }}/>
        <div className="color-header-tools">
          <ToolButton icon={WandSparkles} label="Full Automix" hint="Criar uma proposta de mixagem" onClick={()=>{setPendingSong(null);setModal("full");}} disabled={!!busy}/>
          <button aria-label="Salvar projeto" data-tip={shortcutTitle("file.save")} disabled={!p||!!busy} onClick={()=>void call("save").then(r=>{if(r)setNotice("Projeto salvo.");})}><Save size={17}/></button>
          <CommandCenter/><WorkspaceMenu layout={layout} onChange={setLayout}/>
          <button aria-label="Configurações" data-tip="Configurar a DAW" onClick={()=>showSettings()}><Settings2 size={17}/></button>
        </div>
      </header>
      {session?.recovery?.recovered && <div role="status" className="recovery-notice">{session.recovery.note}</div>}
      {job?.active && <div role="status" className="job-progress"><span>{busy} · {job.total ? `${Math.min(100,100*job.processed/job.total).toFixed(0)}%` : `${(job.processed/1048576).toFixed(1)} MiB`} · {job.unit}</span>{job.total&&<progress max={job.total} value={job.processed}/>}{['vocal_analyze','vocal_prepare','vocal_plan','vocal_preview','vocal_tighten','vocal_width','vocal_export','open','import','master_analyze','master_propose','master_export','export_stems','master_reference_load','section_candidates','music_analysis'].includes(job.operation)&&<button disabled={job.cancel_requested} onClick={()=>{void api("job_cancel");}}> {job.cancel_requested?'Cancelando…':'Cancelar processamento'}</button>}</div>}
      <div className="transport" hidden={!transportVisible}>
        <div className="transport-buttons">
          <button
            className="icon"
            aria-label="Voltar ao início" data-tip={shortcutTitle("transport.start")}
            disabled={!ready}
            onClick={() =>
              call("transport", { action: "seek", seconds: 0 }, true)
            }
          >
            <SkipBack />
          </button>
          <button
            className={`play ${status.playing ? "active" : ""}`}
            aria-label={status.playing ? "Pausar" : "Reproduzir"} data-tip={shortcutTitle("transport.toggle")}
            disabled={!ready}
            onClick={() =>
              call(
                "transport",
                { action: ref.current.status.playing ? "pause" : "play" },
                true,
              )
            }
          >
            {status.playing ? (
              <Pause fill="currentColor" />
            ) : (
              <Play fill="currentColor" />
            )}
          </button>
          <button
            className="icon"
            aria-label="Parar" data-tip={shortcutTitle("transport.stop")}
            disabled={!ready}
            onClick={() => call("transport", { action: "stop" }, true)}
          >
            <Square />
          </button>
        </div>
        <div className="time-display">
          {clock(status.position)}
          <small>
            {p?.sample_rate === 44100 ? "44.1" : "48"} kHz{" "}

          </small>
        </div>
        <div className="transport-loop">
          <button
            disabled={!ready}
            aria-label="Repetir trecho" data-tip={shortcutTitle("transport.cycle")} aria-pressed={status.loop_enabled} className={status.loop_enabled ? "active" : ""}
            onClick={() =>
              call(
                "transport",
                {
                  action: "loop",
                  enabled: !status.loop_enabled,
                  start: p?.loop_start ?? 0,
                  end: p?.loop_end || duration,
                },
                true,
              )
            }
          >
            <Repeat2 size={16} />
          </button>
          <button aria-label="Marcar região" data-tip="Criar uma região no cursor"
            disabled={!ready}
            onClick={() => {
              setRegionId(null);
              setRegionStart(status.position);
              setRegionEnd(Math.min(duration, status.position + 30));
              setModal("regions");
            }}
          >
            <Flag size={16}/>
          </button>
        </div>
        {view !== "master" && <div className="ab-group">
          <span>
            A/B
          </span>
          <button
            aria-label="Ouvir mix atual" data-tip="Ouvir mix atual" aria-pressed={session?.comparison === "current"} className={session?.comparison === "current" ? "active" : ""}
            onClick={() => compare("current")}
            disabled={!ready || !!busy}
          >
            <b>A</b>
          </button>
          <button
            aria-label="Ouvir proposta de mixagem" data-tip="Ouvir proposta de mixagem" aria-pressed={session?.comparison === "proposal"} className={session?.comparison === "proposal" ? "active" : ""}
            onClick={() => compare("proposal")}
            disabled={!proposal || !!busy}
          >
            <b>B</b>
          </button>
          <button
            aria-label="Ouvir stems originais" data-tip="Ouvir stems originais" aria-pressed={session?.comparison === "original"} className={session?.comparison === "original" ? "active" : ""}
            onClick={() => compare("original")}
            disabled={!ready || !!busy}
          >
            <Layers3 size={16}/>
          </button>
          {session?.original_master && <button aria-label="Ouvir master original" data-tip="Ouvir master original" aria-pressed={session?.comparison === "master_original"} className={session?.comparison === "master_original" ? "active" : ""} onClick={() => compare("master_original")} disabled={!ready || !!busy}><Disc3 size={16}/></button>}
          {session?.comparison === "listen" && <button className="active" onClick={() => compare("current")}>Encerrar solo de par</button>}
        </div>}
        <div className="history-controls">
          <button
            className="icon"
            aria-label="Desfazer" data-tip={shortcutTitle("edit.undo")}
            disabled={!p || p.version_index === 0 || !!busy}
            onClick={() => call("undo")}
          >
            <Undo2 />
          </button>
          <button
            className="icon"
            aria-label="Refazer" data-tip={shortcutTitle("edit.redo")}
            disabled={!p || p.version_index >= p.versions.length - 1 || !!busy}
            onClick={() => call("redo")}
          >
            <Redo2 />
          </button>
          <button
            className="icon"
            aria-label="Histórico de versões" data-tip="Abrir histórico de versões"
            onClick={() => setModal("history")}
            disabled={!p}
          >
            <History />
          </button>
        </div>
        <button
          className={`dsp-load ${status.dsp_load > 75 ? "warning" : ""}`}
          onClick={() => setLowVisual(!lowVisual)}
          title="Reduzir frequência dos medidores"
        >
          <Activity size={14} />
          <span>
            DSP <b>{fmt(status.dsp_load, 0)}%</b>
          </span>
        </button>
      </div>
      {(error || status.error) && (
        <div className="error-banner" role="alert">
          <Info size={16} />
          <span>{error || status.error}</span>
          <button
            aria-label="Fechar aviso"
            className="icon"
            onClick={() => {
              setError("");
              if (status.error) setStatus({ ...status, error: null });
            }}
          >
            <X size={15} />
          </button>
        </div>
      )}
      {notice && (
        <div className="notice-banner">
          <Check size={15} />
          <span>{notice}</span>
          <button
            className="icon"
            onClick={() => setNotice("")}
            aria-label="Fechar notificação"
          >
            <X size={15} />
          </button>
        </div>
      )}
      {ready && <nav className="workspace-modes" aria-label="Visualização da mix">
            <div className="daw-workflow-menu"><details><summary>Arquivo</summary><div className="daw-menu-items"><button onClick={()=>setModal('new')}>Novo projeto · Ctrl+N</button><button onClick={()=>void openProject()}>Abrir projeto · Ctrl+O</button><button disabled={!!busy} onClick={()=>void call('save')}>Salvar · Ctrl+S</button><button disabled={!!busy} onClick={()=>void importFiles(false)}>Importar áudio</button><button disabled={!!busy} onClick={()=>{setSampleRate(p?.sample_rate??48000);setExportPath('');setExportMode('master');setModal('export');}}>Exportar mix</button></div></details></div>
            <ToolButton icon={SlidersVertical} label="Mixer" hint={shortcutTitle('view.mixer')} aria-pressed={layout.panels.mixer.open} onClick={()=>navigateView('mixer')}/>
            <ToolButton icon={ClipboardList} label="Plano de mixagem" hint={shortcutTitle('view.plan')} aria-pressed={layout.panels.plan.open} onClick={showPlan}/>
            <ToolButton icon={LayoutPanelTop} label="Restaurar layout do projeto" onClick={()=>setLayout(presetLayout('project'))}/>
            <ToolButton icon={PanelLeft} label="Inspector" hint={shortcutTitle('view.left')} aria-pressed={layout.panels.inspector.open} onClick={()=>toggleZone('left')}/>
            <ToolButton icon={PanelBottom} label="Zona inferior" hint={shortcutTitle('view.lower')} onClick={()=>toggleZone('bottom')}/>
            <ToolButton icon={PanelRight} label="Zona direita" hint={shortcutTitle('view.right')} onClick={()=>toggleZone('right')}/>
            <ToolButton icon={AudioWaveform} label="Transporte" hint={shortcutTitle('view.transport')} aria-pressed={transportVisible} onClick={()=>setTransportVisible(v=>!v)}/>
          </nav>}
      <div className="color-workbench">
      {projectSidebar&&<ProjectSidebar name={p?.name} recents={recents} busy={!!busy} onClose={()=>setProjectSidebar(false)} onNew={()=>setModal("new")} onOpen={()=>void openProject()}
        onSave={()=>void call("save").then(r=>{if(r)setNotice("Projeto salvo.");})} onHistory={()=>{setMessagesTab("history");setLayout(current=>openPanel(current,"engineer"));}}
        onRecent={r=>{void call("open",{path:r.path});}} onDemo={async()=>{const parent=await open({directory:true,multiple:false,title:"Pasta para o projeto sintético de exemplo"});if(typeof parent==="string")await call("demo",{parent});}}/>}
      <Workspace layout={layout} onChange={setLayout} panels={[
        {id: "engineer", title: "AI Mix Engineer", content: engineerPanel},
        {id: "plan", title: "Mix Plan", content: <MixPlanPanel proposal={proposal ?? null} tracks={tracks} busy={!!busy} comparison={session?.comparison ?? "current"} onPreview={() => { void call("preview", {}, true); }} onApply={() => { void call("apply"); }} onReject={() => { void call("reject"); }} onEdit={() => { if (proposal) {setEditJSON(JSON.stringify(proposal.plan, null, 2)); setModal("plan");} }}/>},
        {id: "mixer", title: "Mixer", content: mixerPanel},
        {id: "editor", title: track ? `Editor · ${track.name}` : "Editor", content: session&&layout.panels.editor.open&&<EventEditor key={session.project.id} session={session} status={status} selected={selected??''} index={clipIndex} busy={!!busy} onCall={call}/>},
        {id: "inspector", title: track ? `Inspector · ${track.name}` : "Inspector", content: inspectorPanel},
      ]}>
        <main className={`workstation view-${view}`}>
          <div className="workspace-heading">
            <span>
              <AudioLines size={14} /> {p?.name || "MULTITRACK"}{" "}
              <b>{tracks.length.toString().padStart(2, "0")}</b>
            </span>
            <div>
              {ready && view === "timeline" && <label className="timeline-zoom">Zoom <select aria-label="Zoom da timeline" value={zoom} onChange={e => setZoom(+e.target.value)}>{[1,2,4,8].map(v => <option key={v} value={v}>{v}×</option>)}</select></label>}
              {session?.music_analysis && <span className="music-estimates" title="Estimativas musicais locais; confirme ouvindo.">≈ {session.music_analysis.bpm ? `${fmt(session.music_analysis.bpm, 0)} BPM` : "BPM indeterminado"} · {session.music_analysis.key || "Tonalidade indeterminada"}</span>}
              {session?.comparison && session.comparison !== "current" && <span className="comparison-state">Parâmetros A · ouvindo {({proposal:"Mix Proposal",listen:"par",original:"stems originais",master_original:"master original",master_proposal:"Master Proposal",pre_master:"Pre-master",reference:"Reference"} as Record<string,string>)[session.comparison] ?? session.comparison}</span>}
              {ignoredMasking.length > 0 && ["canvas","space"].includes(view) && <button onClick={() => setIgnoredMasking([])} title="Exibir novamente candidatos a masking">Mostrar {ignoredMasking.length} ignorados</button>}
              {session?.memory_budget&&<span className="tiny" title={session.memory_budget.scope}>{session.memory_budget.aggregate_minutes.toFixed(1)} min somados · {(session.memory_budget.estimated_managed_bytes/1048576).toFixed(0)} MiB estimados · cache em disco</span>}

              <button aria-label="Adicionar stems" data-tip="Importar pistas de áudio"
                disabled={!p || !!busy}
                onClick={() => importFiles(false)}
              >
                <Import size={15} />
              </button>
              <button
                className="icon"
                disabled={!p || !!busy}
                onClick={() => importFiles(true)}
                title="Importar pasta"
              >
                <FolderOpen size={15} />
              </button>
              <button
                className="icon"
                disabled={!ready || !!busy}
                onClick={() => call("analyze")}
                title="Analisar projeto"
              >
                <Activity size={15} />
              </button>
            </div>
          </div>
          <div className={`arrangement ${dragging ? "drop-active" : ""}`}>
            {(!ready || view === "timeline") && <section className="timeline">
              {!p ? (
                <div className="welcome">
                  <picture className="welcome-art">
                    <img
                      src="/brand/ycs-universe-wide.jpg"
                      alt="Yanko Creative Studio: asa luminosa ciano em um universo azul e violeta."
                      width={1536}
                      height={864}
                      decoding="async"
                    />
                  </picture>
                  <div className="welcome-content compact-welcome">
                    <h1>YCS <em>Music DAW</em></h1>
                    <div className="welcome-actions">
                      <ToolButton className="primary workflow-entry" icon={FilePlus} label="Novo projeto" hint="Criar um projeto" disabled={!!busy} onClick={()=>setModal('new')}/>
                      <ToolButton className="workflow-entry" icon={FolderOpen} label="Abrir projeto" hint="Abrir um projeto existente" disabled={!!busy} onClick={openProject}/>
                      <ToolButton className="workflow-entry" icon={WandSparkles} label="Full Automix" hint="Criar uma proposta de mixagem" disabled={!!busy} onClick={()=>{setPendingSong(null);setModal('full');}}/>
                    </div>
                  </div>
                </div>
              ) : !ready ? (
                <div className="empty-stems">
                  <div className="drop-icon">
                    <Import size={38} />
                  </div>
                  <h2>Arraste o áudio para cá</h2>
                  <p>WAV · FLAC · MP3 · AIFF · Ogg Vorbis · CAF PCM · M4A ALAC</p>
                  <span>
                    Até 24 stems · 96 min somados (8×12 ou 12×8) · Mono/estéreo
                  </span>
                  <div>
                    <button
                      className="primary"
                      onClick={() => importFiles()}
                      disabled={!!busy}
                    >
                      <Plus /> Selecionar arquivos
                    </button>
                    <button onClick={() => importFiles(true)} disabled={!!busy}>
                      <FolderOpen /> Selecionar pasta
                    </button>
                  </div>

                </div>
              ) : (
                <>
                  <div className="timeline-zoom-scroll"><div className="timeline-zoom-content" style={{minWidth: `${zoom * 100}%`}}>
                  <div className="ruler">
                    <div>TRACK / ROLE</div>
                    <div className="ruler-time">
                      {[0, 1, 2, 3, 4].map((i) => (
                        <span key={i} style={{ left: `${i * 25}%` }}>
                          {clock((duration * i) / 4).slice(0, 5)}
                        </span>
                      ))}
                    </div>
                  </div>
                  {p.sections.length > 0 && (
                    <div className="regions-row">
                      <span>REGIÕES</span>
                      <div>
                        {p.sections.map((s) => (
                          <button
                            key={s.id}
                            style={{
                              left: `${(s.start / duration) * 100}%`,
                              width: `${((s.end - s.start) / duration) * 100}%`,
                            }}
                            title={`${s.name}: ${clock(s.start)}–${clock(s.end)}`}
                            onClick={() =>
                              call(
                                "transport",
                                { action: "seek", seconds: s.start },
                                true,
                              )
                            }
                          >
                            {s.name}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                  <div className="track-scroll">
                    {tracks.map((t, i) => {
                      const fx = p.mix.tracks[t.id];
                      return (
                        <div
                          className={`track-row ${t.id === selected ? "selected" : ""} ${fx.mute ? "muted" : ""}`}
                          key={t.id}
                          style={
                            {
                              "--track-color": trackColor(t),
                            } as React.CSSProperties
                          }
                        >
                          <div
                            className="track-label"
                            onClick={() => selectTrack(t.id)}
                          >
                            <span className="track-number" title={`Faixa ${i+1}`}><TrackSymbol role={t.role}/></span>
                            <div>
                              <strong title={t.name}>{t.name}</strong>
                              <small>
                                {t.role.replaceAll("_", " ")}
                                {p.plans.some((plan) =>
                                  plan.actions.some((a) => a.track_id === t.id),
                                ) && <Sparkles size={10} />}
                              </small>
                            </div>
                            <div className="ms">
                              <button
                                className={fx.mute ? "muted-btn" : ""}
                                disabled={!!busy}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  change([
                                    action(
                                      t.id,
                                      "gain",
                                      "mute",
                                      fx.mute ? 0 : 1,
                                    ),
                                  ]);
                                }}
                              >
                                M
                              </button>
                              <button
                                className={fx.solo ? "solo" : ""}
                                disabled={!!busy}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  change([
                                    action(
                                      t.id,
                                      "gain",
                                      "solo",
                                      fx.solo ? 0 : 1,
                                    ),
                                  ]);
                                }}
                              >
                                S
                              </button>
                            </div>
                          </div>
                          <div
                            className="wave-lane"
                            onClick={(event) => {
                              selectTrack(t.id);
                              const r =
                                event.currentTarget.getBoundingClientRect();
                              call(
                                "transport",
                                {
                                  action: "seek",
                                  seconds: Math.max(
                                    0,
                                    Math.min(
                                      duration,
                                      ((event.clientX - r.left) / r.width) *
                                        duration,
                                    ),
                                  ),
                                },
                                true,
                              );
                            }}
                          >
                            <div
                              className="clip-block"
                              style={{
                                width: `${(t.duration / duration) * 100}%`,
                              }}
                            >
                              <small>
                                {t.channels === 1 ? "MONO" : "STEREO"}{" "}
                                <span>{fmt(t.metrics.peak_dbfs)} dBFS</span>
                              </small>
                              <Waveform track={t} />
                            </div>
                            <div
                              className="playhead"
                              style={{
                                left: `${Math.min(100, (status.position / duration) * 100)}%`,
                              }}
                            />
                          </div>
                        </div>
                      );
                    })}
                    <div className="timeline-bottom">
                      <ShieldCheck size={13} /> Processamento não destrutivo{" "}
                      <span>
                        Timeline {fmt(duration / 60, 1)} min · {tracks.length} stems · {fmt(tracks.reduce((total, t) => total + t.duration, 0) / 60, 1)} min somados
                      </span>
                    </div>
                  </div>
                  </div></div>
                </>
              )}
              {dragging && (
                <div className="drop-overlay">
                  <Import size={35} />
                  <h2>Solte para importar em 00:00.000</h2>
                </div>
              )}
            </section>}
            {ready && view === "spectrum" && p && <SpectrumLab project={p} status={status} comparison={session?.comparison ?? "current"} selected={selected} onSelect={selectTrack} busy={!!busy} fps={lowVisual ? 2 : settings.analyzer_fps ?? 12}
              onToggleSolo={id => void change([action(id, "gain", "solo", p.mix.tracks[id].solo ? 0 : 1)])}
              onListenPair={ids => void call("masking_listen", {ids})}
              onPlan={plan => { void call("edit_plan", {plan}); showPlan(); }}/>}
            {ready && view === "canvas" && visualProps && <MixCanvas {...visualProps}/>}
            {ready && view === "space" && visualProps && <Suspense fallback={<div className="visual-loading"><LoaderCircle className="spin"/> Abrindo Mix Space…</div>}><MixSpace {...visualProps}/></Suspense>}
            {ready && session && <DawWorkspace key={session.project.id} session={session} status={status} busy={!!busy} selected={selected??tracks[0]?.id??''} index={clipIndex} onCall={call} onImport={()=>void importFiles(false)} active={view==='arrange'} onSelect={(id,index)=>{setSelected(id);setClipIndex(index);}} onEditor={id=>{if(id!==selected)setClipIndex(0);setSelected(id);setLayout(current=>openPanel(current,'editor','bottom'));}}/>}
            {ready && view === "vocals" && session && <VocalStudio key={session.project.id} session={session} status={status} busy={!!busy} onCall={call} onImport={()=>void importFiles(false)} aiReady={aiReady}/>}
            {ready && view === "master" && session && <MasterWorkspace key={session.project.id} session={session} status={status} busy={!!busy} aiReady={aiReady} onCall={call} onFocus={focusMaster} onExport={() => {setSampleRate(p?.sample_rate ?? 48000);setExportMode("master");setExportPath("");setExportReportPath("");setModal("export");}} onMixPlan={async plan => {const result=await call("edit_plan",{plan});if(result?.proposal)showPlan();}}/>}

          </div>

        </main>
      </Workspace>
      </div>
      <footer className="statusbar">
        <span>
          <Lock size={11} /> LOCAL AUDIO <i /> AUTOSAVE {p ? "ON" : "—"}
        </span>
        <span>
          {status.device} <i /> {lowVisual ? "LOW VISUAL CPU" : `${settings.analyzer_fps ?? 12} Hz METERS`}{" "}
          {status.dsp_load > 75 && (
            <b className="warning">· DSP alto: reduza canais/FX</b>
          )}
        </span>
        <span>v{settings.version} · Projeto + Editor + Mix · BETA</span>
      </footer>
      {modal && (
        <div
          className="modal-backdrop"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget && !busy) {
              setModal("");
              setKey("");
            }
          }}
        >
          <section
            className={`modal ${modal === "separation" ? "turbo-dialog" : ""} ${modal === "plan" ? "large" : ""} ${modal === "full" ? "full-auto-dialog" : ""}`}
            ref={modalRef}
            tabIndex={-1}
            onKeyDown={event => {
              if (event.key === "Escape") {
                event.preventDefault(); event.stopPropagation();
                if (!((modal === "separation" || modal === "full") && busy)) { setModal(""); setKey(""); }
              }
              if (event.key !== "Tab") return;
              const elements = Array.from(event.currentTarget.querySelectorAll<HTMLElement>('button:not([disabled]),a[href],input:not([disabled]),textarea:not([disabled]),select:not([disabled]),[tabindex="0"]')).filter(el => el.getClientRects().length);
              const first = elements[0], last = elements[elements.length - 1];
              if (!first) { event.preventDefault(); return; }
              if (event.shiftKey && (document.activeElement === first || document.activeElement === event.currentTarget)) { event.preventDefault(); last.focus(); }
              else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
            }}
            role="dialog"
            aria-modal="true"
            aria-label={modal}
          >
            <div className="modal-top">
              <span>
                {
                  (
                    {
                      new: "NEW PROJECT",
                      settings: `SETTINGS → ${settingsTab.toUpperCase()}`,
                      export: "SMART EXPORT · MIX + MASTER",
                      history: "VERSION HISTORY",
                      plan: "EDIT MIX PLAN",
                      regions: "REGIÕES MUSICAIS",
                      reverb: "SHARED REVERB BUS",
                      separation: "SEPARAR MÚSICA EM STEMS", full: "FULL AUTOMIX",
                    } as Record<string, string>
                  )[modal]
                }
              </span>
              <button
                className="icon"
                aria-label="Fechar janela"
                disabled={(modal === "separation" || modal === "full") && !!busy}
                onClick={() => {
                  setModal("");
                  setKey("");
                }}
              >
                <X />
              </button>
            </div>
            {modal === "full" && <FullAutoPanel session={session} busy={!!busy} onCall={call} onClose={()=>setModal("")} onExport={()=>setModal("export")} onSong={async (selectedStyle,resume)=>{
              try {
                const input=pendingSong??await open({multiple:false,title:"Música de até 10 minutos",filters:[{name:"Áudio",extensions:importExtensions}]});
                if(typeof input!=="string")return;
                if(resume){await call("full_auto_resume",{input});return;}
                const destination=await open({multiple:false,directory:true,title:"Onde salvar o projeto Full Auto?"});
                if(typeof destination!=="string")return;
                const result=await call("full_auto_start",{input,parent:destination,sample_rate:sampleRate,style:selectedStyle,online:false});
                if(result?.project){setSelected(null);setPendingSong(null);}
              }catch{setError("Não foi possível abrir a música ou o destino.");}
            }}/>}
            {modal === "separation" && <SeparationPanel busy={!!busy} tracks={tracks} processing={p?.mix.tracks} onToggle={(id,key)=>{if(p)void change([action(id,"gain",key,p.mix.tracks[id][key]?0:1)]);}}
              onAudition={async id=>{await change(tracks.map(t=>action(t.id,"gain","solo",t.id===id?1:0)));await call("transport",{action:"play"},true);}} onClose={()=>setModal("")} onStart={async()=>{
              const input=await open({multiple:false,title:"Escolha uma música de até 10 minutos",filters:[{name:"Áudio",extensions:importExtensions}]});
              if(typeof input!=="string")return false;
              const destination=await open({multiple:false,directory:true,title:"Onde salvar o projeto?"});
              if(typeof destination!=="string")return false;
              const result=await call("separate_song",{input,parent:destination,sample_rate:sampleRate});
              if(result?.project){setSelected(null);setView("timeline");return true;}return false;
            }}/>}
            {modal === "new" && (
              <>
                <h2>Um novo espaço para sua música.</h2>
                <label>
                  Nome do projeto
                  <input
                    value={projectName}
                    onChange={(e) => setProjectName(e.target.value)}
                    autoFocus
                  />
                </label>
                <label>
                  Pasta do projeto
                  <div className="inline-field">
                    <input
                      readOnly
                      value={parent}
                      placeholder="Escolha onde salvar"
                    />
                    <button
                      onClick={async () => {
                        try {
                          const dir = await open({
                            directory: true,
                            multiple: false,
                          });
                          if (typeof dir === "string") setParent(dir);
                        } catch (e) {
                          setError(String(e));
                        }
                      }}
                    >
                      <FolderOpen />
                    </button>
                  </div>
                </label>
                <label>
                  Sample rate
                  <select
                    value={sampleRate}
                    onChange={(e) => setSampleRate(+e.target.value)}
                  >
                    <option value={48000}>48 kHz</option>
                    <option value={44100}>44.1 kHz</option>
                  </select>
                </label>
                <p className="hint">
                  As stems serão copiadas para a pasta .stempilot. Arquivos
                  originais são preservados.
                </p>
                <button
                  className="primary wide"
                  disabled={!parent || !projectName.trim() || !!busy}
                  onClick={async () => {
                    const s = await call("new", {
                      name: projectName,
                      parent,
                      sample_rate: sampleRate,
                    });
                    if (s) {
                      setSelected(null);
                      setModal("");
                      if (pendingImports.length) { const paths = pendingImports; setPendingImports([]); await call("import", {paths}); }
                    }
                  }}
                >
                  <Plus /> Create project
                </button>
              </>
            )}
            {modal === "settings" && (
              <>
                <nav className="settings-tabs">{["Audio", "AI", "Stems", "Visual", "Project", "Diagnostics"].map(tab => <button key={tab} className={settingsTab === tab ? "selected" : ""} onClick={() => setSettingsTab(tab)}>{tab}</button>)}</nav>
                {settingsTab === "Diagnostics" && <DiagnosticsPanel busy={!!busy} onCall={call}/>}
                {settingsTab === "AI" && <>
                <h2>Seu áudio fica com você.</h2>
                <p>
                  O modelo recebe o comando, nomes e papéis das tracks,
                  métricas, parâmetros e decisões recentes. Nenhum arquivo de
                  áudio é enviado.
                </p>
                <div className="secure-note">
                  <ShieldCheck />
                  <div>
                    Windows Credential Manager
                    <small>
                      A chave não é salva no projeto, navegador ou logs.
                    </small>
                  </div>
                </div>
                <label>
                  OpenAI API key
                  <input
                    autoComplete="off"
                    type="password"
                    value={key}
                    onChange={(e) => setKey(e.target.value)}
                    placeholder={
                      settings.key_configured
                        ? "Chave configurada · digite para substituir"
                        : "Cole sua API key"
                    }
                  />
                </label>
                <label>
                  Modelo
                  <input
                    value={model}
                    onChange={(e) => setModel(e.target.value)}
                  />
                </label>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={online}
                    onChange={(e) => setOnline(e.target.checked)}
                  />{" "}
                  Ativar IA online para comandos solicitados por mim
                </label>
                <p className="hint">
                  Requisições são cobradas na sua conta de API. ChatGPT Pro e
                  créditos de API são separados. Sem chave, use todos os
                  recursos locais.
                </p>
                <div className="button-row">
                  <button
                    disabled={!!busy || !settings.key_configured}
                    onClick={async () => {
                      const result = await call("delete_key");
                      if (!result?.deleted) return;
                      setSettings({
                        ...settings,
                        key_configured: false,
                        enabled: false,
                      });
                      setOnline(false);
                      setKey("");
                    }}
                  >
                    Remover chave
                  </button>
                  <button
                    className="primary"
                    disabled={!!busy}
                    onClick={async () => {
                      const s = await call("configure_ai", {
                        key,
                        model,
                        enabled: online,
                      });
                      setKey("");
                      if (s) {
                        setSettings(s);
                        setModal("");
                      }
                    }}
                  >
                    <Save /> Salvar configuração
                  </button>
                </div>
                </>}
                {settingsTab === "Audio" && <>
                  <h2>Saída de áudio</h2><p>As alterações serão usadas na próxima abertura do dispositivo. Pause antes de mudar a saída.</p>
                  <label>Dispositivo<select value={preferences.output_device ?? ""} onChange={e => setPreferences({...preferences, output_device: e.target.value})}><option value="">Saída padrão do Windows</option>{devices.filter(Boolean).map(device => <option key={device} value={device}>{device}</option>)}</select></label>
                  <label>Buffer<select value={preferences.buffer_frames ?? 0} onChange={e => setPreferences({...preferences, buffer_frames: +e.target.value})}>{[[0,"Padrão do dispositivo"],[256,"256 frames"],[512,"512 frames"],[1024,"1024 frames"],[2048,"2048 frames"]].map(([value,label]) => <option key={value} value={value}>{label}</option>)}</select></label>
                  <div className="export-info"><span>Motor ativo</span><strong>{status.device}</strong><span>Sample rate ativo</span><strong>{status.sample_rate} Hz</strong><span>Projeto</span><strong>{p?.sample_rate ?? sampleRate} Hz</strong></div>
                  <StudioHint label="Taxa de amostragem" text="Escolha a taxa do projeto na criação e a taxa de saída na exportação."/>
                </>}
                {settingsTab === "Stems" && <PerformancePanel busy={!!busy} onRun={call}/>}
                {settingsTab === "Visual" && <>
                  <div className="button-row"><button onClick={()=>setPreferences({...preferences,visual_quality:'medium',analyzer_fps:30,reduced_motion:false})}>Perfil 16 GB · edição fluida</button><button onClick={()=>setPreferences({...preferences,visual_quality:'low',analyzer_fps:8,reduced_motion:true})}>Perfil econômico · 8 GB</button></div>
                  <StudioHint label="Perfil visual" text="O perfil de 16 GB atualiza os medidores a 30 Hz."/>
                  <h2>O áudio tem prioridade.</h2>
                  <label>Qualidade do 3D<select value={preferences.visual_quality ?? "medium"} onChange={e => setPreferences({...preferences, visual_quality: e.target.value as Settings["visual_quality"]})}><option value="low">Baixa · menor consumo</option><option value="medium">Equilibrada</option><option value="high">Alta</option></select></label>
                  <label>Atualização do analyzer<select value={preferences.analyzer_fps ?? 12} onChange={e => setPreferences({...preferences, analyzer_fps: +e.target.value})}>{[4,8,12,30].map(v => <option key={v} value={v}>{v} FPS</option>)}</select></label>
                  <label className="check"><input type="checkbox" checked={preferences.reduced_motion ?? false} onChange={e => setPreferences({...preferences, reduced_motion:e.target.checked})}/> Reduzir movimento</label>
                  <StudioHint label="Vista 3D" text="Trocar de modo libera a vista 3D."/>
                </>}
                {settingsTab === "Project" && <>
                  <h2>Projetos locais, decisões reversíveis.</h2>
                  <label>Autosave<select value={preferences.autosave_seconds ?? 30} onChange={e => setPreferences({...preferences, autosave_seconds:+e.target.value})}>{[15,30,60,120].map(v => <option key={v} value={v}>A cada {v} segundos</option>)}</select></label>
                  <p>Waveforms e métricas são armazenadas no projeto; os arquivos originais continuam intactos. Use Save ou Ctrl+S a qualquer momento.</p>{session && <code className="path">{session.path}</code>}
                </>}
                {!["AI", "Stems", "Diagnostics"].includes(settingsTab) && <button className="primary wide" disabled={!!busy} onClick={async () => {const result = await call("configure_settings", {visual_quality: preferences.visual_quality ?? "medium", analyzer_fps: preferences.analyzer_fps ?? 12, reduced_motion: preferences.reduced_motion ?? false, autosave_seconds: preferences.autosave_seconds ?? 30, buffer_frames: preferences.buffer_frames ?? 0, output_device: preferences.output_device ?? ""}); if(result) {setSettings(result); setPreferences(result); setNotice("Preferências salvas."); setModal("");}}}><Save/> Salvar preferências</button>}
              </>
            )}
            {modal === "export" && (
              <>
                <h2>Pronta para sair do estúdio.</h2>
                <label>Conteúdo<select value={exportMode} disabled={!!busy} onChange={e => {setExportMode(e.target.value); setExportPath("");setExportReportPath("");}}><option value="master">Master · estado confirmado</option><option value="pre_master">Pre-master · bypass da master chain</option><option value="acapella">Acapella · tracks de voz</option><option value="instrumental">Instrumental · sem Lead/Backing Vocal</option><option value="stems">Stems processadas · export legado</option></select></label>
                <p>
                  WAV estéreo · DSP do estado confirmado e cauda de reverb. Preview não aplicado, compensação A/B e Translation não entram no arquivo.
                </p>
                {exportMode !== "stems" ? <><label>Formato<select value={exportFormat} disabled={!!busy} onChange={e=>{setExportFormat(e.target.value);setExportPath("");setExportReportPath("");}}><option value="pcm16">PCM 16-bit</option><option value="pcm24">PCM 24-bit</option><option value="float32">32-bit float</option></select></label><label className="check"><input type="checkbox" checked={exportFormat !== "float32" && exportDither} disabled={exportFormat === "float32" || !!busy} onChange={e=>setExportDither(e.target.checked)}/> Dither TPDF na quantização para PCM inteiro</label><StudioHint label="Dither" text="O dither é usado nas exportações inteiras selecionadas."/></> : <p className="hint">Stems processadas: caminho legado em 24-bit. Confira o manifesto; não equivale a aplicar a master estéreo inteira em cada stem.</p>}
                <label>
                  Sample rate
                  <select
                    value={sampleRate}
                    disabled={!!busy}
                    onChange={(e) => {setSampleRate(+e.target.value);setExportPath("");setExportReportPath("");}}
                  >
                    <option value={48000}>48 kHz</option>
                    <option value={44100}>44.1 kHz</option>
                  </select>
                </label>
                {sampleRate !== p?.sample_rate && (
                  <p className="warning">
                    Haverá resampling sinc de {p?.sample_rate} para {sampleRate}{" "}
                    Hz.
                  </p>
                )}
                <div className="export-info">
                  <span>Mix</span>
                  <strong>{p?.versions[p.version_index].name}</strong>
                  <span>Destino</span>
                  <code>{session?.path}\exports</code>
                </div>
                {exportPath ? (
                  <>
                    <div className="success">
                      <Check /> {exportMode === "stems" ? "Stems processadas exportadas" : "WAV exportado"}
                    </div>
                    <code className="path">{exportPath}</code>
                    {exportReportPath && <><p>Master Report salvo junto ao WAV:</p><code className="path">{exportReportPath}</code></>}
                    <button
                      className="wide"
                      onClick={() => call("reveal", {}, true)}
                    >
                      <FolderOpen /> Abrir pasta de exportações
                    </button>
                  </>
                ) : (
                  <button
                    className="primary wide"
                    disabled={!!busy}
                    onClick={async () => {
                      const result = await call(exportMode === "stems" ? "export_stems" : "master_export", {
                        name: p?.name,
                        sample_rate: sampleRate,
                        ...(exportMode !== "stems" ? {mode:exportMode,format:exportFormat,dither:exportFormat !== "float32" && exportDither} : {}),
                      });
                      if (result?.path) {setExportPath(result.path);setExportReportPath(result.report_path ?? "");}
                    }}
                  >
                    {busy ? <LoaderCircle className="spin" /> : <Download />}{" "}
                    {exportMode === "stems" ? "Export processed stems" : "Export WAV"}
                  </button>
                )}
              </>
            )}
            {modal === "history" && (
              <>
                <h2>Cada decisão tem volta.</h2>
                <div className="version-list">
                  {p?.versions.map((v, i) => (
                    <button
                      className={i === p.version_index ? "selected" : ""}
                      key={v.id}
                      disabled={!!busy}
                      onClick={() => call("restore", { index: i })}
                    >
                      <span>
                        {i === p.version_index ? (
                          <Check size={16} />
                        ) : (
                          <History size={16} />
                        )}
                      </span>
                      <div>
                        <strong>{v.name}</strong>
                        <small>
                          {new Date(v.at * 1000).toLocaleString("pt-BR")} ·{" "}
                          {v.plan?.actions.length ?? 0} mudanças
                        </small>
                      </div>
                    </button>
                  ))}
                </div>
                <p className="hint">
                  Nova edição após undo inicia uma ramificação e substitui o
                  caminho de redo. Versões anteriores seguem salvas na pasta
                  versions.
                </p>
              </>
            )}
            {modal === "plan" && (
              <>
                <p>
                  O validador rejeita parâmetros desconhecidos, tracks
                  inexistentes e valores fora dos limites.
                </p>
                <textarea
                  className="json-editor"
                  value={editJSON}
                  onChange={(e) => setEditJSON(e.target.value)}
                  spellCheck={false}
                />
                <button
                  className="primary wide"
                  disabled={!!busy}
                  onClick={async () => {
                    try {
                      const plan = JSON.parse(editJSON);
                      const result = await call("edit_plan", { plan });
                      if (result) setModal("");
                    } catch {
                      setError("JSON inválido. Revise a sintaxe.");
                    }
                  }}
                >
                  Validate & prepare
                </button>
              </>
            )}
            {modal === "regions" && (
              <>
                <h2>Dê contexto ao contraste.</h2>
                {session?.music_analysis && <div className="music-analysis-summary"><strong>ESTIMATIVAS MUSICAIS</strong><p>{session.music_analysis.bpm ? `${fmt(session.music_analysis.bpm, 0)} BPM · confiança ${String(session.music_analysis.bpm_confidence ?? "baixa")}` : "BPM indeterminado"}<br/>{session.music_analysis.key ? `${session.music_analysis.key} · confiança ${String(session.music_analysis.key_confidence ?? "baixa")}` : "Tonalidade indeterminada"}</p><small>Seções e tonalidade são candidatas. Edite nomes e limites após ouvir a música.</small></div>}
                <StudioHint label="Limites da região" text="Defina o início e o fim da região em segundos."/>
                <div className="button-row">
                  <button disabled={!ready || !!busy} onClick={async () => {
                    const analysis = await call("music_analysis");
                    if (analysis) await call("session", {}, true);
                  }}><Activity size={14}/> Analisar mix atual</button>
                  <button disabled={!ready || !!busy || p?.feature_flags?.section_intelligence === false} onClick={async () => {const result=await call("section_candidates");if(result?.candidates)setSectionCandidates(result.candidates);}}><Sparkles size={14}/> Sugerir regiões · revisar primeiro</button>
                </div>
                <p className="hint">Nomes e limites inferidos são candidatos experimentais, não uma identificação certa de verso/refrão/drop. Cada região só entra no projeto após sua confirmação. Regiões existentes continuam editáveis.</p>
                {sectionCandidates.length>0&&<section aria-label="Regiões sugeridas" className="master-section-candidates"><h3>Revisar {sectionCandidates.length} candidatas</h3>{sectionCandidates.map(candidate=><article key={candidate.id}><strong>{candidate.name} · {fmt(candidate.start)}–{fmt(candidate.end)} s</strong><p>{candidate.reason} · {candidate.confidence}</p><div className="button-row"><button disabled={!!busy} onClick={async()=>{const result=await call("section",{name:candidate.name,start:candidate.start,end:candidate.end});if(result?.project)setSectionCandidates(items=>items.filter(item=>item.id!==candidate.id));}}>Aceitar região</button><button disabled={!!busy} onClick={()=>{setRegionId(null);setRegionName(candidate.name);setRegionStart(candidate.start);setRegionEnd(candidate.end);}}>Ajustar no formulário</button><button disabled={!!busy} onClick={()=>setSectionCandidates(items=>items.filter(item=>item.id!==candidate.id))}>Descartar sugestão</button></div></article>)}</section>}
                {session?.music_analysis?.note && <p className="hint">{String(session.music_analysis.note)}</p>}
                <label>
                  Nome
                  <input
                    value={regionName}
                    onChange={(e) => setRegionName(e.target.value)}
                  />
                </label>
                <div className="form-columns">
                  <label>
                    Início (s)
                    <input
                      type="number"
                      min={0}
                      max={duration}
                      step={0.01}
                      value={regionStart}
                      onChange={(e) => setRegionStart(+e.target.value)}
                    />
                  </label>
                  <label>
                    Fim (s)
                    <input
                      type="number"
                      min={0}
                      max={duration}
                      step={0.01}
                      value={regionEnd}
                      onChange={(e) => setRegionEnd(+e.target.value)}
                    />
                  </label>
                </div>
                <div className="button-row">
                  <button
                    disabled={!!busy}
                    onClick={() =>
                      call(
                        "transport",
                        {
                          action: "loop",
                          enabled: true,
                          start: regionStart,
                          end: regionEnd,
                        },
                        true,
                      )
                    }
                  >
                    Usar como loop
                  </button>
                  <button
                    className="primary"
                    disabled={!!busy}
                    onClick={async () => {
                      const result = await call("section", {
                        id: regionId,
                        name: regionName,
                        start: regionStart,
                        end: regionEnd,
                      });
                      if (result) setModal("");
                    }}
                  >
                    Salvar região
                  </button>
                </div>
                <ul>
                  {p?.sections.map((s) => (
                    <li key={s.id}>
                      {s.name} · {clock(s.start)}–{clock(s.end)}
                      <button disabled={!!busy} onClick={() => {setRegionId(s.id); setRegionName(s.name); setRegionStart(s.start); setRegionEnd(s.end);}}>Editar</button>
                      <button disabled={!!busy} onClick={() => call("delete_section", {id:s.id})}>Remover</button>
                    </li>
                  ))}
                </ul>
              </>
            )}
            {modal === "reverb" && p && (
              <>
                <h2>Um espaço compartilhado.</h2>
                <StudioHint label="Reverb" text="Envie áudio de cada pista ao reverb estéreo."/>
                {(
                  [
                    ["decay", 0.2, 6, "s"],
                    ["predelay", 0, 250, "ms"],
                    ["damping", 0, 0.95, ""],
                    ["wet", 0, 1, ""],
                  ] as const
                ).map(([k, min, max, unit]) => (
                  <Control
                    key={k}
                    label={k}
                    value={p.mix.reverb[k]}
                    min={min}
                    max={max}
                    step={k === "predelay" ? 1 : 0.01}
                    unit={unit}
                    disabled={!!busy}
                    onCommit={(v) => change([action("master", "reverb", k, v)])}
                  />
                ))}
              </>
            )}
            {busy && modal !== "export" && (
              <p className="modal-busy">
                <LoaderCircle className="spin" size={16} />
                {busy}
              </p>
            )}
            {error && (
              <p className="modal-error" role="alert">
                {error}
              </p>
            )}
          </section>
        </div>
      )}
    </div>
  );
}
