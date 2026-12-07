from __future__ import annotations

import json
import os
import queue
import random
import sys
import threading
import traceback
from datetime import datetime
from pathlib import Path

import tkinter as tk
from tkinter import filedialog, messagebox, ttk

from pcm.style_model import build_style_model, load_style_model, save_style_model
from pcm.composer import NOTE_NAMES, compose_to_midi
from pcm.style_aware import finalize_v05_model
from pcm.project_store import load_project, save_project
from pcm.calibration import (ensure_labels, load_labels, save_label, run_calibration,
                             format_report, resource_path, resolve_track, atomic_json)

APP_NAME = "Personal Composition Model"
APP_VERSION = "0.5.3"
SUPPORTED_AUDIO = {".wav", ".mp3", ".flac", ".ogg", ".m4a", ".aac"}


def app_root() -> Path:
    if getattr(sys, "frozen", False):
        return Path(os.getenv("LOCALAPPDATA", Path.home())) / "PersonalCompositionModel"
    return Path(__file__).resolve().parent


ROOT = app_root()
DATA = ROOT / "data"
MODELS = DATA / "models"
EXPORTS = DATA / "exports"
CACHE = DATA / "source-cache"
PROJECT_FILE = DATA / "project.json"
LABELS_FILE = DATA / "calibration" / "tonal_labels.json"
DIAGNOSTICS = DATA / "diagnostics"
for d in (DATA, MODELS, EXPORTS, CACHE):
    d.mkdir(parents=True, exist_ok=True)

LOG_FILE = DATA / "pcm_startup.log"


def write_log(message: str):
    try:
        with LOG_FILE.open("a", encoding="utf-8") as fh:
            fh.write(f"[{datetime.now().isoformat(timespec='seconds')}] {message}\n")
    except Exception:
        pass


def install_exception_logger():
    def _hook(exc_type, exc_value, exc_tb):
        write_log(
            "UNCAUGHT EXCEPTION\n"
            + "".join(traceback.format_exception(exc_type, exc_value, exc_tb))
        )
        try:
            messagebox.showerror(
                APP_NAME,
                f"O PCM encontrou um erro ao iniciar.\n\nLog: {LOG_FILE}\n\n{exc_value}",
            )
        except Exception:
            pass

    sys.excepthook = _hook


class PCMApp(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title(APP_NAME)
        self.geometry("1240x820")
        self.minsize(1020, 690)
        self.configure(bg="#0b1020")

        self.project = load_project(PROJECT_FILE)
        self.current_model = None
        self.worker_q: queue.Queue = queue.Queue()
        self.busy = False
        ensure_labels(LABELS_FILE)

        self._setup_style()
        self._build_ui()
        self._refresh_engine_status()
        self.after(120, self._poll_worker)

    def _setup_style(self):
        style = ttk.Style(self)
        try:
            style.theme_use("clam")
        except Exception:
            pass

        # PCM v0.5 visual system: darker, calmer and less "default Tkinter".
        self.C = {
            "bg": "#070A0E",
            "surface": "#0D131B",
            "surface2": "#121B26",
            "surface3": "#182433",
            "text": "#EAF4F1",
            "muted": "#7F94A6",
            "accent": "#65E6C4",
            "accent2": "#A78BFA",
            "line": "#223244",
            "danger": "#FF7A90",
        }
        self.configure(bg=self.C["bg"])

        style.configure("TFrame", background=self.C["bg"])
        style.configure("Hero.TFrame", background=self.C["surface"])
        style.configure("Panel.TFrame", background=self.C["surface2"])
        style.configure("Inset.TFrame", background=self.C["surface3"])

        style.configure(
            "TLabel",
            background=self.C["bg"],
            foreground=self.C["text"],
            font=("Segoe UI", 10),
        )
        style.configure(
            "HeroTitle.TLabel",
            background=self.C["surface"],
            foreground=self.C["text"],
            font=("Segoe UI Semibold", 24),
        )
        style.configure(
            "HeroSub.TLabel",
            background=self.C["surface"],
            foreground=self.C["muted"],
            font=("Segoe UI", 10),
        )
        style.configure(
            "Eyebrow.TLabel",
            background=self.C["surface"],
            foreground=self.C["accent"],
            font=("Segoe UI Semibold", 9),
        )
        style.configure(
            "PanelTitle.TLabel",
            background=self.C["surface2"],
            foreground=self.C["text"],
            font=("Segoe UI Semibold", 15),
        )
        style.configure(
            "PanelSub.TLabel",
            background=self.C["surface2"],
            foreground=self.C["muted"],
            font=("Segoe UI", 9),
        )
        style.configure(
            "Panel.TLabel",
            background=self.C["surface2"],
            foreground=self.C["text"],
            font=("Segoe UI", 10),
        )
        style.configure(
            "Pill.TLabel",
            background=self.C["surface3"],
            foreground=self.C["accent"],
            font=("Segoe UI Semibold", 9),
            padding=(10, 5),
        )
        style.configure(
            "Status.TLabel",
            background=self.C["bg"],
            foreground=self.C["muted"],
            font=("Segoe UI", 9),
        )

        style.configure(
            "TButton",
            background=self.C["surface3"],
            foreground=self.C["text"],
            borderwidth=0,
            focusthickness=0,
            padding=(12, 9),
            font=("Segoe UI Semibold", 9),
        )
        style.map(
            "TButton",
            background=[
                ("active", "#203044"),
                ("pressed", "#182536"),
            ],
        )
        style.configure(
            "Accent.TButton",
            background=self.C["accent"],
            foreground="#07110F",
            borderwidth=0,
            padding=(14, 10),
            font=("Segoe UI Semibold", 9),
        )
        style.map(
            "Accent.TButton",
            background=[
                ("active", "#83EFD3"),
                ("pressed", "#52CFAF"),
            ],
        )

        style.configure(
            "TEntry",
            fieldbackground=self.C["surface3"],
            foreground=self.C["text"],
            insertcolor=self.C["text"],
            bordercolor=self.C["line"],
            lightcolor=self.C["line"],
            darkcolor=self.C["line"],
            padding=7,
        )
        style.configure(
            "TCombobox",
            fieldbackground=self.C["surface3"],
            background=self.C["surface3"],
            foreground=self.C["text"],
            arrowcolor=self.C["accent"],
            bordercolor=self.C["line"],
            padding=5,
        )
        style.map(
            "TCombobox",
            fieldbackground=[("readonly", self.C["surface3"])],
            foreground=[("readonly", self.C["text"])],
        )
        style.configure(
            "TSpinbox",
            fieldbackground=self.C["surface3"],
            foreground=self.C["text"],
            arrowsize=13,
            bordercolor=self.C["line"],
            padding=5,
        )

        style.configure(
            "TNotebook",
            background=self.C["bg"],
            borderwidth=0,
            tabmargins=(0, 0, 0, 0),
        )
        style.configure(
            "TNotebook.Tab",
            background=self.C["bg"],
            foreground=self.C["muted"],
            borderwidth=0,
            padding=(18, 11),
            font=("Segoe UI Semibold", 9),
        )
        style.map(
            "TNotebook.Tab",
            background=[("selected", self.C["surface2"])],
            foreground=[
                ("selected", self.C["accent"]),
                ("active", self.C["text"]),
            ],
        )

        style.configure(
            "Treeview",
            background=self.C["surface2"],
            fieldbackground=self.C["surface2"],
            foreground=self.C["text"],
            borderwidth=0,
            rowheight=32,
            font=("Segoe UI", 9),
        )
        style.configure(
            "Treeview.Heading",
            background=self.C["surface3"],
            foreground=self.C["muted"],
            borderwidth=0,
            font=("Segoe UI Semibold", 9),
            padding=7,
        )
        style.map(
            "Treeview",
            background=[("selected", "#263E4A")],
            foreground=[("selected", self.C["text"])],
        )

    def _build_ui(self):
        hero = ttk.Frame(self, style="Hero.TFrame")
        hero.pack(fill="x", padx=22, pady=(20, 10))

        left = ttk.Frame(hero, style="Hero.TFrame")
        left.pack(side="left", fill="x", expand=True, padx=20, pady=18)

        ttk.Label(
            left,
            text="PERSONAL COMPOSITION MODEL  /  0.5.3",
            style="Eyebrow.TLabel",
        ).pack(anchor="w")
        ttk.Label(
            left,
            text="Style-Aware DNA",
            style="HeroTitle.TLabel",
        ).pack(anchor="w", pady=(2, 1))
        ttk.Label(
            left,
            text=(
                "Aprende composição por função musical, agora com Bar-Aligned Scan, "
                "Lead Extractor v2, Tonal Contract e acoplamento Kick ↔ Bass."
            ),
            style="HeroSub.TLabel",
        ).pack(anchor="w")

        ttk.Label(
            hero,
            text="PSYTRANCE READY  ◉",
            style="Pill.TLabel",
        ).pack(side="right", padx=20)

        self.notebook = ttk.Notebook(self)
        self.notebook.pack(
            fill="both",
            expand=True,
            padx=22,
            pady=(4, 10),
        )

        self.library_tab = ttk.Frame(self.notebook)
        self.learn_tab = ttk.Frame(self.notebook)
        self.diagnostics_tab = ttk.Frame(self.notebook)
        self.compose_tab = ttk.Frame(self.notebook)
        self.about_tab = ttk.Frame(self.notebook)

        self.notebook.add(self.library_tab, text="01  CORPUS")
        self.notebook.add(self.learn_tab, text="02  LEARN")
        self.notebook.add(self.diagnostics_tab, text="03  DIAGNOSTICS")
        self.notebook.add(self.compose_tab, text="04  COMPOSE")
        self.notebook.add(self.about_tab, text="05  ABOUT")

        self._build_library()
        self._build_learn()
        self._build_diagnostics()
        self._build_compose()
        self._build_about()
        self._refresh_library()

        footer = ttk.Frame(self)
        footer.pack(fill="x", padx=24, pady=(0, 14))
        self.status = tk.StringVar(
            value="Pronto. Monte o corpus e treine um DNA v0.5."
        )
        ttk.Label(
            footer,
            text="●",
            foreground=self.C["accent"],
            background=self.C["bg"],
            font=("Segoe UI", 9),
        ).pack(side="left")
        ttk.Label(
            footer,
            textvariable=self.status,
            style="Status.TLabel",
        ).pack(side="left", padx=(7, 0))

    def _build_library(self):
        panel = ttk.Frame(self.library_tab, style="Panel.TFrame")
        panel.pack(fill="both", expand=True, padx=8, pady=12)

        top = ttk.Frame(panel, style="Panel.TFrame")
        top.pack(fill="x", padx=18, pady=(16, 10))

        title = ttk.Frame(top, style="Panel.TFrame")
        title.pack(side="left", fill="x", expand=True)
        ttk.Label(
            title,
            text="Training Corpus",
            style="PanelTitle.TLabel",
        ).pack(anchor="w")
        ttk.Label(
            title,
            text="As gravações continuam no seu disco. O PCM guarda apenas features, cache e stems de análise.",
            style="PanelSub.TLabel",
        ).pack(anchor="w", pady=(2, 0))

        self.catalog_count_var = tk.StringVar(value="0 TRACKS")
        ttk.Label(
            top,
            textvariable=self.catalog_count_var,
            style="Pill.TLabel",
        ).pack(side="right")

        actions = ttk.Frame(panel, style="Panel.TFrame")
        actions.pack(fill="x", padx=18, pady=(2, 10))
        ttk.Button(
            actions,
            text="+ ADD TRACKS",
            command=self.add_files,
            style="Accent.TButton",
        ).pack(side="left")
        ttk.Button(
            actions,
            text="ADD FOLDER",
            command=self.add_folder,
        ).pack(side="left", padx=8)
        ttk.Button(
            actions,
            text="REMOVE SELECTED",
            command=self.remove_selected,
        ).pack(side="left")

        self.tree = ttk.Treeview(
            panel,
            columns=("file", "status"),
            show="headings",
        )
        self.tree.heading("file", text="SOURCE AUDIO")
        self.tree.heading("status", text="STATUS")
        self.tree.column("file", width=860)
        self.tree.column("status", width=170, anchor="center")
        self.tree.pack(
            fill="both",
            expand=True,
            padx=18,
            pady=(0, 18),
        )

    def _build_learn(self):
        panel = ttk.Frame(self.learn_tab, style="Panel.TFrame")
        panel.pack(fill="x", padx=8, pady=(12, 8))

        heading = ttk.Frame(panel, style="Panel.TFrame")
        heading.pack(fill="x", padx=18, pady=(16, 10))
        ttk.Label(
            heading,
            text="Style-Aware Training",
            style="PanelTitle.TLabel",
        ).pack(anchor="w")
        ttk.Label(
            heading,
            text=(
                "v0.5 reaprende o corpus. O scan agora começa em compassos reais e o perfil Psytrance "
                "usa Tonal Field, Lead v2 e Kick/Bass coupling."
            ),
            style="PanelSub.TLabel",
            wraplength=980,
        ).pack(anchor="w", pady=(2, 0))

        self.model_name = tk.StringVar(value="Yanko")
        self.analysis_mode_var = tk.StringVar(value="TURBO Neural (MDX)")
        self.style_profile_var = tk.StringVar(value="Psytrance")
        self.mode_prior_var = tk.StringVar(value=self.project.get("mode_prior", "MOSTLY MINOR"))
        self.scan_seconds_var = tk.IntVar(value=90)
        self.engine_status_var = tk.StringVar(value="Turbo Engine: checking…")

        grid = ttk.Frame(panel, style="Panel.TFrame")
        grid.pack(fill="x", padx=18, pady=(4, 12))

        ttk.Label(grid, text="MODEL", style="Panel.TLabel").grid(
            row=0, column=0, sticky="w", pady=(0, 4)
        )
        ttk.Entry(
            grid,
            textvariable=self.model_name,
            width=24,
        ).grid(row=1, column=0, sticky="w", padx=(0, 14))

        ttk.Label(grid, text="STYLE PROFILE", style="Panel.TLabel").grid(
            row=0, column=1, sticky="w", pady=(0, 4)
        )
        ttk.Combobox(
            grid,
            textvariable=self.style_profile_var,
            values=["Psytrance", "General"],
            width=18,
            state="readonly",
        ).grid(row=1, column=1, sticky="w", padx=(0, 14))

        ttk.Label(grid, text="ANALYSIS", style="Panel.TLabel").grid(
            row=0, column=2, sticky="w", pady=(0, 4)
        )
        ttk.Combobox(
            grid,
            textvariable=self.analysis_mode_var,
            values=["TURBO Neural (MDX)", "DSP Fast (fallback)"],
            width=23,
            state="readonly",
        ).grid(row=1, column=2, sticky="w", padx=(0, 14))

        ttk.Label(grid, text="SCAN / TRACK", style="Panel.TLabel").grid(
            row=0, column=3, sticky="w", pady=(0, 4)
        )
        ttk.Spinbox(
            grid,
            from_=45,
            to=240,
            increment=15,
            textvariable=self.scan_seconds_var,
            width=7,
        ).grid(row=1, column=3, sticky="w")

        ttk.Label(grid, text="MODE PRIOR", style="Panel.TLabel").grid(
            row=0, column=4, sticky="w", padx=(14, 0), pady=(0, 4))
        ttk.Combobox(grid, textvariable=self.mode_prior_var,
                     values=["AUTO", "MOSTLY MINOR", "BALANCED", "MINOR ONLY"],
                     width=15, state="readonly").grid(row=1, column=4, sticky="w", padx=(14, 0))

        engine = ttk.Frame(panel, style="Inset.TFrame")
        engine.pack(fill="x", padx=18, pady=(0, 16))
        ttk.Label(
            engine,
            textvariable=self.engine_status_var,
            background=self.C["surface3"],
            foreground=self.C["accent"],
            font=("Segoe UI Semibold", 9),
        ).pack(side="left", padx=12, pady=10)
        ttk.Button(
            engine,
            text="PREPARE ENGINE",
            command=self.prepare_turbo_engine,
        ).pack(side="right", padx=(8, 12), pady=7)
        ttk.Button(
            engine,
            text="TRAIN DNA v0.5.3",
            command=self.train_model,
            style="Accent.TButton",
        ).pack(side="right", pady=7)

        self.learn_log = tk.Text(
            self.learn_tab,
            height=19,
            bg=self.C["surface"],
            fg="#CFE9E1",
            insertbackground=self.C["accent"],
            selectbackground="#29453F",
            relief="flat",
            highlightthickness=1,
            highlightbackground=self.C["line"],
            font=("Cascadia Mono", 9),
            padx=14,
            pady=12,
        )
        self.learn_log.pack(
            fill="both",
            expand=True,
            padx=8,
            pady=(0, 10),
        )

    def _build_diagnostics(self):
        panel = ttk.Frame(self.diagnostics_tab, style="Panel.TFrame")
        panel.pack(fill="x", padx=8, pady=(12, 8))
        ttk.Label(panel, text="Tonal Center · Calibration", style="PanelTitle.TLabel").pack(
            anchor="w", padx=18, pady=(16, 5))
        ttk.Label(panel, text="Cadastre suas próprias referências de calibração e, se conhecida, a tônica. "
                  "Os labels avaliam o resultado e nunca entram no detector.", style="PanelSub.TLabel",
                  wraplength=1000).pack(anchor="w", padx=18, pady=(0, 10))
        controls = ttk.Frame(panel, style="Panel.TFrame")
        controls.pack(fill="x", padx=18, pady=(0, 12))
        self.label_track_var = tk.StringVar()
        self.label_mode_var = tk.StringVar(value="minor")
        self.label_tonic_var = tk.StringVar(value="UNKNOWN")
        self.label_track_combo = ttk.Combobox(controls, textvariable=self.label_track_var, width=28, state="normal")
        self.label_track_combo.pack(side="left")
        self.label_track_combo.bind("<<ComboboxSelected>>", self._select_label)
        ttk.Combobox(controls, textvariable=self.label_mode_var, values=["UNKNOWN", "minor", "major"],
                     width=9, state="readonly").pack(side="left", padx=8)
        ttk.Combobox(controls, textvariable=self.label_tonic_var, values=["UNKNOWN"] + NOTE_NAMES,
                     width=9, state="readonly").pack(side="left")
        ttk.Button(controls, text="SAVE LABEL", command=self.save_calibration_label).pack(side="left", padx=8)
        ttk.Button(controls, text="OPEN REPORTS", command=self.open_diagnostics).pack(side="left")
        ttk.Button(controls, text="RUN CALIBRATION", style="Accent.TButton",
                   command=self.run_diagnostics).pack(side="right")
        self.diagnostic_summary = tk.StringVar(value="Ainda não avaliado · 4 labels de modo · tônicas não informadas")
        ttk.Label(panel, textvariable=self.diagnostic_summary, style="PanelSub.TLabel").pack(
            anchor="w", padx=18, pady=(0, 12))
        self.diagnostic_tree = ttk.Treeview(self.diagnostics_tab,
            columns=("track", "key", "mode", "tonic", "confidence"), show="headings", height=5)
        for column, title, width in (("track", "TRACK", 300), ("key", "DETECTED", 160),
                                     ("mode", "MODE LABEL", 150), ("tonic", "TONIC LABEL", 150),
                                     ("confidence", "CONFIDENCE", 140)):
            self.diagnostic_tree.heading(column, text=title)
            self.diagnostic_tree.column(column, width=width)
        self.diagnostic_tree.pack(fill="x", padx=8, pady=(0, 8))
        self.diagnostic_log = tk.Text(self.diagnostics_tab, bg=self.C["surface"], fg="#CFE9E1",
            relief="flat", font=("Cascadia Mono", 9), padx=14, pady=12, wrap="word", height=15)
        self.diagnostic_log.pack(fill="both", expand=True, padx=8, pady=(0, 10))
        self._refresh_labels()

    def _refresh_labels(self):
        tracks = [l["track"] for l in load_labels(LABELS_FILE)]
        tracks += [str(p) for p in self.project.get("audio_files", []) if str(p) not in tracks]
        self.label_track_combo["values"] = tracks
        if not self.label_track_var.get() and tracks:
            self.label_track_var.set(tracks[0])
            self._select_label()

    def _select_label(self, event=None):
        selected = self.label_track_var.get()
        label = next((l for l in load_labels(LABELS_FILE) if l["track"] == selected), {})
        self.label_mode_var.set(label.get("expected_mode") or "UNKNOWN")
        self.label_tonic_var.set(label.get("expected_tonic") or "UNKNOWN")

    def save_calibration_label(self):
        if self.busy:
            self.status.set("Aguarde o diagnóstico/treino atual antes de editar labels.")
            return
        try:
            save_label(LABELS_FILE, self.label_track_var.get(), self.label_mode_var.get(), self.label_tonic_var.get())
            self._refresh_labels()
            self.diagnostic_summary.set("Label salvo · execute a calibração para avaliar novamente")
        except Exception as exc:
            messagebox.showerror(APP_NAME, str(exc))

    def run_diagnostics(self):
        if self.busy:
            self.status.set("Já existe uma análise em andamento.")
            return
        self.busy = True
        self.diagnostic_log.delete("1.0", "end")
        self.status.set("Avaliando Calibration Set…")
        self.project["mode_prior"] = self.mode_prior_var.get()
        save_project(self.project, PROJECT_FILE)
        args = (list(self.project.get("audio_files", [])),
                "neural" if self.analysis_mode_var.get().startswith("TURBO") else "dsp",
                max(45, int(self.scan_seconds_var.get())), self.style_profile_var.get().lower(),
                self.mode_prior_var.get())
        threading.Thread(target=self._diagnostic_worker, args=args, daemon=True).start()

    def _diagnostic_worker(self, files, mode, scan, profile, prior):
        try:
            previous = DIAGNOSTICS / "tonal_report.json"
            baseline = previous if previous.exists() else None
            report = run_calibration(files, LABELS_FILE, CACHE, DIAGNOSTICS, analysis=mode,
                scan_seconds=scan, style_profile=profile, mode_prior=prior, baseline_path=baseline,
                log=lambda msg: self.worker_q.put(("diagnostic_log", msg)))
            self.worker_q.put(("diagnostic_done", report))
        except Exception as exc:
            self.worker_q.put(("error", f"Calibration: {exc}"))

    def _show_diagnostic_report(self, report):
        self.diagnostic_tree.delete(*self.diagnostic_tree.get_children())
        for row in report["tracks"]:
            key = f"{row.get('detected_tonic', '')} {row.get('detected_mode', '')}".strip() or "MISSING / ERROR"
            confidence = f"{row.get('confidence', 0):.0%}" if row.get("detected_mode") else "—"
            self.diagnostic_tree.insert("", "end", values=(row["track"], key, row["mode_result"],
                                                          row["tonic_result"], confidence))
        m = report["metrics"]
        accuracy = f"{m['mode_accuracy']:.0%}" if m["mode_accuracy"] is not None else "NOT EVALUATED"
        self.diagnostic_summary.set(f"{report['quality_gate']} · Mode {accuracy} · "
            f"{m['analyzed_tracks']}/{m['labeled_tracks']} analisadas · regressões {m['regression_count']}")
        self.diagnostic_log.insert("end", "\n" + format_report(report) + f"\nRelatório: {DIAGNOSTICS}\n")
        self.diagnostic_log.see("1.0")

    def _build_compose(self):
        panel = ttk.Frame(self.compose_tab, style="Panel.TFrame")
        panel.pack(fill="x", padx=8, pady=(12, 8))

        ttk.Label(
            panel,
            text="Composition Console",
            style="PanelTitle.TLabel",
        ).grid(
            row=0,
            column=0,
            columnspan=12,
            sticky="w",
            padx=18,
            pady=(16, 2),
        )
        ttk.Label(
            panel,
            text=(
                "No perfil Psytrance, Tonal Lock mantém Lead/Bass/Texture no mesmo campo tonal "
                "e o groove usa o DNA de Kick ↔ Bass aprendido no novo treino."
            ),
            style="PanelSub.TLabel",
        ).grid(
            row=1,
            column=0,
            columnspan=12,
            sticky="w",
            padx=18,
            pady=(0, 12),
        )

        self.key_var = tk.StringVar(value="AUTO")
        self.mode_var = tk.StringVar(value="AUTO")
        self.bars_var = tk.IntVar(value=32)
        self.seed_var = tk.IntVar(value=random.randint(1, 999999))
        self.identity_var = tk.IntVar(value=92)
        self.fingerprint_var = tk.IntVar(value=88)
        self.tonal_lock_var = tk.IntVar(value=99)

        controls = [
            ("KEY", self.key_var, ["AUTO"] + NOTE_NAMES, "combo"),
            ("MODE", self.mode_var, ["AUTO", "major", "minor"], "combo"),
            ("BARS", self.bars_var, None, "spin"),
            ("SEED", self.seed_var, None, "entry"),
            ("IDENTITY", self.identity_var, None, "percent"),
            ("FINGERPRINT", self.fingerprint_var, None, "percent"),
            ("TONAL LOCK", self.tonal_lock_var, None, "percent"),
        ]

        for idx, (label, variable, values, kind) in enumerate(controls):
            box = ttk.Frame(panel, style="Panel.TFrame")
            box.grid(
                row=2,
                column=idx,
                sticky="w",
                padx=(18 if idx == 0 else 4, 4),
                pady=(0, 12),
            )
            ttk.Label(
                box,
                text=label,
                style="PanelSub.TLabel",
            ).pack(anchor="w", pady=(0, 3))

            if kind == "combo":
                ttk.Combobox(
                    box,
                    textvariable=variable,
                    values=values,
                    width=8 if label == "KEY" else 9,
                    state="readonly",
                ).pack()
            elif kind == "spin":
                ttk.Spinbox(
                    box,
                    from_=8,
                    to=256,
                    textvariable=variable,
                    width=7,
                ).pack()
            elif kind == "entry":
                ttk.Entry(
                    box,
                    textvariable=variable,
                    width=10,
                ).pack()
            else:
                ttk.Spinbox(
                    box,
                    from_=0,
                    to=100,
                    textvariable=variable,
                    width=7,
                ).pack()

        action_row = ttk.Frame(panel, style="Panel.TFrame")
        action_row.grid(
            row=3,
            column=0,
            columnspan=12,
            sticky="ew",
            padx=18,
            pady=(2, 16),
        )
        ttk.Button(
            action_row,
            text="GENERATE STYLE-AWARE MIDI",
            command=self.generate,
            style="Accent.TButton",
        ).pack(side="left")
        ttk.Button(
            action_row,
            text="OPEN EXPORTS",
            command=self.open_exports,
        ).pack(side="left", padx=8)
        ttk.Label(
            action_row,
            text="Recommended · ID 92  /  FP 88  /  TL 99",
            background=self.C["surface2"],
            foreground=self.C["muted"],
            font=("Segoe UI", 9),
        ).pack(side="right")

        self.compose_output = tk.Text(
            self.compose_tab,
            height=16,
            bg=self.C["surface"],
            fg="#CFE9E1",
            insertbackground=self.C["accent"],
            selectbackground="#29453F",
            relief="flat",
            highlightthickness=1,
            highlightbackground=self.C["line"],
            font=("Cascadia Mono", 9),
            padx=14,
            pady=12,
        )
        self.compose_output.pack(
            fill="both",
            expand=True,
            padx=8,
            pady=(0, 10),
        )

    def _build_about(self):
        panel = ttk.Frame(self.about_tab, style="Panel.TFrame")
        panel.pack(fill="both", expand=True, padx=8, pady=12)

        ttk.Label(
            panel,
            text="PCM v0.5.3 · Calibration & Groove",
            style="PanelTitle.TLabel",
        ).pack(anchor="w", padx=20, pady=(20, 6))

        text = (
            "Tonal Center Engine ranks 12 tonics independently of the old key and classifies mode afterwards. "
            "Mode Prior can favor minor in ambiguous material while preserving strong major evidence.\n\n"
            "DIAGNOSTICS evaluates persistent partial labels. Unknown tonics remain unlabeled; missing audio is never a pass. "
            "Confidence values describe heuristic evidence, not measured musical accuracy.\n\n"
            "Bar-Aligned Scan preserves rhythmic phase across excerpts.\n\n"
            "Lead Extractor v2.1 compares key-independent MDX and instrumental F0 candidates "
            "inside the instrumental and uses pYIN + tonal/continuity diagnostics.\n\n"
            "Psytrance mode learns a Tonal Field instead of forcing rapid pop-style chord changes, "
            "detects four-on-the-floor behavior, learns Bass placement relative to Kick, and keeps "
            "persistent analysis stems so future extractors can be tested without repeating MDX.\n\n"
            "Tonal Lock is a generation contract: chromatic notes are only retained when the learned "
            "DNA strongly justifies them.\n\n"
            "Use only recordings for which you have the appropriate rights or authorization."
        )
        ttk.Label(
            panel,
            text=text,
            style="PanelSub.TLabel",
            justify="left",
            wraplength=960,
        ).pack(anchor="nw", padx=20, pady=(0, 20))

    def add_files(self):
        self._add_paths(
            filedialog.askopenfilenames(title="Escolha as músicas")
        )

    def add_folder(self):
        folder = filedialog.askdirectory(
            title="Escolha a pasta do catálogo"
        )
        if not folder:
            return
        self._add_paths(
            [
                str(p)
                for p in Path(folder).rglob("*")
                if p.suffix.lower() in SUPPORTED_AUDIO
            ]
        )

    def _add_paths(self, paths):
        existing = set(self.project.get("audio_files", []))
        for p in paths:
            if Path(p).suffix.lower() in SUPPORTED_AUDIO:
                existing.add(str(Path(p).resolve()))
        self.project["audio_files"] = sorted(existing)
        save_project(self.project, PROJECT_FILE)
        self._refresh_library()
        self.status.set(
            f"{len(self.project['audio_files'])} música(s) na biblioteca."
        )

    def remove_selected(self):
        sel = self.tree.selection()
        if not sel:
            return
        values = [self.tree.item(x, "values")[0] for x in sel]
        self.project["audio_files"] = [
            p
            for p in self.project.get("audio_files", [])
            if p not in values
        ]
        save_project(self.project, PROJECT_FILE)
        self._refresh_library()

    def _refresh_library(self):
        for x in self.tree.get_children():
            self.tree.delete(x)
        files = self.project.get("audio_files", [])
        for p in files:
            state = "READY" if Path(p).exists() else "MISSING"
            self.tree.insert("", "end", values=(p, state))
        if hasattr(self, "catalog_count_var"):
            self.catalog_count_var.set(f"{len(files)} TRACKS")
        if hasattr(self, "label_track_combo"):
            self._refresh_labels()

    def log(self, msg: str):
        self.learn_log.insert("end", msg + "\n")
        self.learn_log.see("end")

    def _refresh_engine_status(self):
        try:
            from pcm.turbo_engine import read_status

            status = read_status()
            self.engine_status_var.set(
                "Turbo Engine: " + str(status.get("message", "não preparado"))
            )
        except Exception:
            self.engine_status_var.set("Turbo Engine: não preparado")

    def prepare_turbo_engine(self):
        if self.busy:
            return
        self.busy = True
        self.status.set("Preparando Turbo Engine…")
        self.log("\n=== PREPARANDO TURBO ENGINE ===")
        threading.Thread(
            target=self._prepare_engine_worker,
            daemon=True,
        ).start()

    def _prepare_engine_worker(self):
        try:
            from pcm.turbo_engine import prepare_engine

            def log_cb(message: str):
                self.worker_q.put(("engine_log", message))

            status = prepare_engine(log=log_cb)
            self.worker_q.put(("engine_ready", status))
        except Exception as exc:
            self.worker_q.put(("error", f"Turbo Engine: {exc}"))

    def train_model(self):
        if self.busy:
            self.status.set("Já existe uma análise em andamento.")
            return
        files = [
            p
            for p in self.project.get("audio_files", [])
            if Path(p).exists()
        ]
        if not files:
            messagebox.showwarning(
                APP_NAME,
                "Adicione pelo menos uma música primeiro.",
            )
            return

        neural = self.analysis_mode_var.get().startswith("TURBO")
        if neural:
            from pcm.turbo_engine import read_status

            status = read_status()
            if not status.get("ready"):
                messagebox.showwarning(
                    APP_NAME,
                    "Prepare o Turbo Engine antes de usar o modo TURBO Neural.\n\n"
                    "Você pode usar DSP Fast agora, mas ele é menos confiável para Lead.",
                )
                return

        self.learn_log.delete("1.0", "end")
        self.status.set("Avaliando e treinando Style-Aware DNA v0.5.3…")

        model_name = self.model_name.get().strip() or "PCM"
        mode = "neural" if neural else "dsp"
        scan_seconds = max(45, int(self.scan_seconds_var.get()))
        style_profile = self.style_profile_var.get().strip().lower() or "general"
        mode_prior = self.mode_prior_var.get()
        self.project["mode_prior"] = mode_prior
        save_project(self.project, PROJECT_FILE)
        self.busy = True

        self.log(
            f"PCM v0.5.3 · {style_profile.upper()} · {mode.upper()} · prior {mode_prior} · "
            f"Bar-Aligned Scan ~{scan_seconds}s/faixa · {len(files)} música(s)"
        )
        threading.Thread(
            target=self._train_worker,
            args=(files, model_name, mode, scan_seconds, style_profile, mode_prior),
            daemon=True,
        ).start()

    def _train_worker(self, files, model_name, mode, scan_seconds, style_profile, mode_prior):
        try:
            from pcm.source_analysis import analyze_source_aware

            # For the named catalog, test the small reference set before the
            # remaining tracks. Its feature cache makes the subsequent loop cheap.
            labels = load_labels(LABELS_FILE)
            has_targets = any(resolve_track(label, files) is not None for label in labels)
            if labels and (has_targets or len(files) > len(labels)):
                previous = DIAGNOSTICS / "tonal_report.json"
                baseline = previous if previous.exists() else None
                report = run_calibration(files, LABELS_FILE, CACHE, DIAGNOSTICS, analysis=mode,
                    scan_seconds=scan_seconds, style_profile=style_profile, mode_prior=mode_prior,
                    baseline_path=baseline, log=lambda msg: self.worker_q.put(("log", msg)))
                self.worker_q.put(("diagnostic_report", report))
                if not report["passed"]:
                    raise RuntimeError("Calibration Set falhou ou está incompleto. Veja DIAGNOSTICS antes de treinar o restante do corpus.")

            feats = []
            for i, p in enumerate(files, 1):
                self.worker_q.put(
                    ("log", f"\n[{i}/{len(files)}] {Path(p).name}")
                )

                def role_log(message: str):
                    # Keep the UI useful without flooding it with every low-level line.
                    interesting = (
                        "⚡" in message
                        or "cache" in message.lower()
                        or "download" in message.lower()
                        or "directml" in message.lower()
                        or "cpu" in message.lower()
                        or "%" in message
                        or "alinhado" in message.lower()
                        or "lead" in message.lower()
                        or "tonal" in message.lower()
                    )
                    if interesting:
                        self.worker_q.put(("log", "    " + message))

                feature = analyze_source_aware(
                    p,
                    CACHE,
                    mode=mode,
                    scan_seconds=scan_seconds,
                    style_profile=style_profile,
                    log=role_log,
                    mode_prior=mode_prior,
                )
                feats.append(feature)

                conf = feature.role_confidence
                sep = feature.role_meta.get("separator", {})
                backend = sep.get("backend", feature.role_mode)
                elapsed = sep.get("elapsed_s", 0.0)
                self.worker_q.put(
                    (
                        "log",
                        "    "
                        + (
                            f"{feature.tempo_bpm:.1f} BPM · "
                            f"{feature.tonic} {feature.mode} · "
                            f"Lead {conf.get('lead', 0):.0%} · "
                            f"Bass {conf.get('bass', 0):.0%} · "
                            f"Harmony {conf.get('harmony', 0):.0%} · "
                            f"Rhythm {conf.get('rhythm', 0):.0%} · "
                            f"Texture {conf.get('texture', 0):.0%} · "
                            f"{backend} {float(elapsed):.1f}s"
                        ),
                    )
                )

            model = build_style_model(feats, model_name)
            model = finalize_v05_model(
                model,
                feats,
                style_profile=style_profile,
            )
            safe_name = (
                "".join(
                    c
                    for c in model_name
                    if c.isalnum() or c in "-_ "
                )
                .strip()
                .replace(" ", "_")
                or "Pai"
            )

            out = MODELS / f"{safe_name}_style_aware_v05.json"
            save_style_model(model, out)

            self.project["last_model"] = str(out)
            save_project(self.project, PROJECT_FILE)
            self.worker_q.put(("trained", (model, out)))
        except Exception as exc:
            self.worker_q.put(("error", str(exc)))

    def _poll_worker(self):
        try:
            while True:
                kind, payload = self.worker_q.get_nowait()

                if kind in ("log", "engine_log"):
                    self.log(str(payload))

                elif kind == "engine_ready":
                    self.busy = False
                    backend = payload.get("backend", "cpu")
                    directml = payload.get("directml", False)
                    label = "DirectML" if directml else backend.upper()
                    self.engine_status_var.set(
                        f"Turbo Engine: pronto · {label}"
                    )
                    self.log(
                        f"\n✓ Turbo Engine pronto · backend {label}"
                    )
                    self.status.set("Turbo Engine pronto.")

                elif kind == "trained":
                    self.busy = False
                    self.current_model, out = payload
                    report = self.current_model.get(
                        "role_confidence",
                        {},
                    )
                    self.log("\n✓ Style-Aware DNA v0.5.3 criado.")
                    for role in (
                        "lead",
                        "bass",
                        "harmony",
                        "rhythm",
                        "texture",
                    ):
                        r = report.get(role, {})
                        self.log(
                            f"    {role.title():8s}: "
                            f"{r.get('accepted_songs', 0)}/{self.current_model.get('song_count', 0)} "
                            f"aceitas · confidence média {r.get('mean', 0):.0%}"
                        )
                    fingerprint = self.current_model.get("fingerprint_dna", {})
                    summary = fingerprint.get("summary", {})
                    self.log(
                        f"\n    Fingerprint recurrence: "
                        f"{float(summary.get('fingerprint_recurrence', 0)):.0%}"
                    )
                    tonal = self.current_model.get("tonal_field_dna", {})
                    kb = self.current_model.get("kick_bass_dna", {})
                    self.log(
                        f"    Estabilidade espectral: {float(tonal.get('stability_mean', 0)):.0%} · "
                        f"chroma fora do campo {float(tonal.get('chromaticity_mean', 0)):.0%}"
                    )
                    coupling = int(kb.get('coupling_sample_count', 0))
                    rolling = f"{float(kb.get('rolling_bass_score', 0)):.0%}" if coupling else "NOT EVALUATED"
                    avoidance = f"{float(kb.get('bass_avoids_kick_score', 0)):.0%}" if coupling else "NOT EVALUATED"
                    self.log(
                        f"    Four-on-floor: {float(kb.get('four_on_floor_score', 0)):.0%} · "
                        f"rolling bass {rolling} · bass avoids kick {avoidance} · "
                        f"{coupling} exemplo(s) aceito(s) de Kick/Bass"
                    )
                    self.log(f"\nModelo: {out}")
                    self.status.set(
                        "Style-Aware DNA v0.5.3 pronto para compor."
                    )
                    self.notebook.select(self.compose_tab)

                elif kind == "diagnostic_log":
                    self.diagnostic_log.insert("end", str(payload) + "\n")
                    self.diagnostic_log.see("end")

                elif kind in ("diagnostic_done", "diagnostic_report"):
                    self._show_diagnostic_report(payload)
                    if not payload["passed"]:
                        self.notebook.select(self.diagnostics_tab)
                    if kind == "diagnostic_done":
                        self.busy = False
                        self.status.set("Calibração concluída. " + payload["quality_gate"])

                elif kind == "error":
                    self.busy = False
                    self.status.set("Erro.")
                    messagebox.showerror(APP_NAME, str(payload))

        except queue.Empty:
            pass

        self.after(120, self._poll_worker)

    def _ensure_model(self):
        model = self.current_model

        if model is None:
            path = self.project.get("last_model")
            if path and Path(path).exists():
                model = load_style_model(Path(path))
                self.current_model = model

        if model is None:
            return None

        if model.get("schema") == "pcm-style-v0.5" and model.get("analysis_version") == "0.5.3":
            return model

        messagebox.showwarning(
            APP_NAME,
            "O PCM v0.5.3 corrigiu a calibração e a grade rítmica.\n\n"
            "Modelos anteriores precisam de reanálise para corrigir a fase e o DNA de Kick/Bass. "
            "Os stems MDX v0.5 compatíveis são reutilizados.\n\n"
            "Valide suas referências em DIAGNOSTICS e treine novamente em LEARN.",
        )
        return None


    def open_exports(self):
        EXPORTS.mkdir(parents=True, exist_ok=True)
        try:
            if hasattr(os, "startfile"):
                os.startfile(str(EXPORTS))
            else:
                messagebox.showinfo(APP_NAME, str(EXPORTS))
        except Exception:
            messagebox.showinfo(APP_NAME, str(EXPORTS))

    def open_diagnostics(self):
        DIAGNOSTICS.mkdir(parents=True, exist_ok=True)
        try:
            if hasattr(os, "startfile"):
                os.startfile(str(DIAGNOSTICS))
            else:
                messagebox.showinfo(APP_NAME, str(DIAGNOSTICS))
        except Exception:
            messagebox.showinfo(APP_NAME, str(DIAGNOSTICS))

    def generate(self):
        model = self._ensure_model()
        if not model:
            if self.current_model is None:
                messagebox.showwarning(
                    APP_NAME,
                    "Treine ou carregue um DNA compatível antes de gerar.",
                )
            return

        key_label = self.key_var.get().replace("#", "s")
        out = EXPORTS / (
            f"pcm_v05_{key_label}_{self.mode_var.get()}_"
            f"id{int(self.identity_var.get())}_"
            f"fp{int(self.fingerprint_var.get())}_"
            f"tl{int(self.tonal_lock_var.get())}_"
            f"{self.seed_var.get()}.mid"
        )

        try:
            info = compose_to_midi(
                model,
                out,
                key=self.key_var.get(),
                mode=self.mode_var.get(),
                bars=int(self.bars_var.get()),
                seed=int(self.seed_var.get()),
                identity_strength=float(self.identity_var.get()) / 100.0,
                fingerprint_strength=float(self.fingerprint_var.get()) / 100.0,
                tonal_lock_strength=float(self.tonal_lock_var.get()) / 100.0,
            )

            self.compose_output.delete("1.0", "end")
            self.compose_output.insert(
                "end",
                json.dumps(info, ensure_ascii=False, indent=2),
            )
            self.compose_output.insert(
                "end",
                "\n\nStyle-Aware v0.5 usa Tonal Contract + Kick/Bass DNA + Personal Fingerprint.",
            )
            self.compose_output.insert(
                "end",
                "\nSugestão inicial Psytrance: Identity 92% · Fingerprint 88% · "
                "Tonal Lock 99% · AUTO/AUTO · 32 compassos.",
            )
            self.compose_output.insert(
                "end",
                f"\n\nArquivo: {out}",
            )
            self.status.set(
                "Composição Style-Aware v0.5 gerada."
            )
        except Exception as exc:
            messagebox.showerror(APP_NAME, str(exc))


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        from pcm.self_test import run_self_test
        i = sys.argv.index("--self-test")
        output = Path(sys.argv[i+1]) if len(sys.argv) > i+1 else DATA / "exe-verification.json"
        raise SystemExit(run_self_test(output, PCMApp))
    if "--diagnostics" in sys.argv:
        from pcm.diagnostics import main as diagnostic_main
        raise SystemExit(diagnostic_main(sys.argv[sys.argv.index("--diagnostics")+1:]))
    install_exception_logger()
    write_log(
        f"Starting {APP_NAME} {APP_VERSION}; "
        f"frozen={getattr(sys, 'frozen', False)}; python={sys.version}"
    )

    try:
        app = PCMApp()
        write_log("UI initialized successfully")
        app.mainloop()
    except Exception:
        write_log(
            "FATAL STARTUP ERROR\n"
            + traceback.format_exc()
        )
        try:
            root = tk.Tk()
            root.withdraw()
            messagebox.showerror(
                APP_NAME,
                f"Falha ao iniciar.\n\nVeja o log em:\n{LOG_FILE}",
            )
            root.destroy()
        except Exception:
            pass
        raise
