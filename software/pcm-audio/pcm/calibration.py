"""Persistent partial labels and evaluation; never a detector input."""
from __future__ import annotations

from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import sys
import unicodedata
from typing import Callable, Dict, Sequence

NOTE_NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
TONIC_ALIASES = {"DB": 1, "EB": 3, "GB": 6, "AB": 8, "BB": 10, "CB": 11, "B#": 0, "E#": 5, "FB": 4}
SUPPORTED_AUDIO = {".wav", ".mp3", ".flac", ".ogg", ".m4a", ".aac"}


def resource_path(name: str) -> Path:
    root = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent.parent))
    return root / "calibration" / name


def atomic_json(path: str | Path, value) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False), encoding="utf-8")
    os.replace(temporary, path)


def track_identity(track: str) -> str:
    return unicodedata.normalize("NFC", str(track).replace("\\", "/")).casefold()


def tonic_pc(tonic) -> int | None:
    if tonic is None or str(tonic).strip().upper() in ("", "UNKNOWN", "AUTO"):
        return None
    if isinstance(tonic, int) and not isinstance(tonic, bool) and 0 <= tonic < 12:
        return tonic
    text = str(tonic).strip().upper().replace("♯", "#").replace("♭", "B")
    if text in NOTE_NAMES:
        return NOTE_NAMES.index(text)
    if text in TONIC_ALIASES:
        return TONIC_ALIASES[text]
    raise ValueError(f"Invalid tonic label: {tonic}")


def validate_labels(labels) -> list[Dict]:
    if not isinstance(labels, list):
        raise ValueError("Calibration labels must be a JSON list")
    seen, result = set(), []
    for label in labels:
        if not isinstance(label, dict) or not isinstance(label.get("track"), str) or not label["track"].strip():
            raise ValueError("Each label needs a non-empty track name")
        identity = track_identity(label["track"])
        if identity in seen:
            raise ValueError(f"Duplicate calibration track: {label['track']}")
        seen.add(identity)
        mode = label.get("expected_mode")
        mode = str(mode).strip().lower() if mode is not None else None
        if mode in ("", "unknown", "auto"):
            mode = None
        if mode not in (None, "major", "minor"):
            raise ValueError(f"Invalid mode label: {mode}")
        pc = tonic_pc(label.get("expected_tonic"))
        if mode is None and pc is None:
            raise ValueError(f"Track has no reference label: {label['track']}")
        result.append({**label, "expected_mode": mode,
                       "expected_tonic": NOTE_NAMES[pc] if pc is not None else None})
    return result


def load_labels(path: str | Path) -> list[Dict]:
    return validate_labels(json.loads(Path(path).read_text(encoding="utf-8-sig")))


def ensure_labels(path: str | Path) -> Path:
    path = Path(path)
    if not path.exists():
        atomic_json(path, load_labels(resource_path("tonal_labels.json")))
    else:
        load_labels(path)  # Do not silently reset user-edited labels.
    return path


def save_label(path: str | Path, track: str, expected_mode=None, expected_tonic=None) -> None:
    labels = load_labels(ensure_labels(path))
    updated = {"track": track, "expected_mode": expected_mode, "expected_tonic": expected_tonic}
    labels = [l for l in labels if track_identity(l["track"]) != track_identity(track)] + [updated]
    atomic_json(path, validate_labels(labels))


def resolve_track(label: Dict, files: Sequence[str | Path]) -> Path | None:
    target = track_identity(label["track"])
    # An explicit path takes precedence. A basename must be unique.
    explicit = Path(label["track"])
    resolved_target = explicit.resolve() if "/" in target and explicit.exists() else None
    exact = [Path(p) for p in files if track_identity(str(Path(p))) == target
             or (resolved_target is not None and Path(p).resolve() == resolved_target)]
    matches = exact or [Path(p) for p in files if track_identity(Path(p).name) == target]
    if not matches and "/" not in target:
        stem = track_identity(Path(target).stem)
        matches = [Path(p) for p in files if track_identity(Path(p).stem) == stem]
        if not matches:
            # The four supplied recordings have this exact artist prefix.
            # Do not use arbitrary suffix/fuzzy matches: remixes and similarly
            # named songs must not silently inherit a reference label.
            matches = [Path(p) for p in files
                       if track_identity(Path(p).stem).removeprefix("yanko - ") == stem]
    matches = list(dict.fromkeys(p.resolve() for p in matches if p.exists()))
    if len(matches) > 1:
        raise ValueError(f"Ambiguous file match for {label['track']}; use an explicit path in the label")
    return matches[0] if matches else None


def feature_prediction(feature) -> Dict:
    engine = feature.tonal_field.get("tonal_center_engine", {})
    lead = feature.role_meta.get("lead_v2", {})
    allowed = set(engine.get("tonal_contract", {}).get("allowed_pitch_classes", []))
    notes = feature.melody_events + feature.bass_events
    duration = sum(float(e.get("duration_s", 0.)) for e in notes)
    in_field = sum(float(e.get("duration_s", 0.)) for e in notes if int(e["midi"]) % 12 in allowed)
    return {
        "detected_tonic": feature.tonic, "detected_mode": feature.mode,
        "tempo_bpm": feature.tempo_bpm, "scan_tempo_bpm": feature.role_meta.get("tempo_scan_bpm"),
        "confidence": engine.get("confidence", 0.), "ambiguous": engine.get("ambiguous", True),
        "ambiguous_mode": engine.get("ambiguous_mode", True),
        "ambiguous_tonic": engine.get("ambiguous_tonic", True),
        "forced_mode": engine.get("mode_diagnostics", {}).get("forced", False),
        "has_tonal_evidence": engine.get("has_tonal_evidence", False),
        "engine": engine,
        "lead": {"candidate": lead.get("selected"), "confidence": feature.role_confidence.get("lead", 0.),
                 "diagnostics": lead},
        "bass_confidence": feature.role_confidence.get("bass", 0.),
        "groove": feature.kick_bass_pattern,
        "rhythm": feature.rhythm_pattern,
        "role_confidence": feature.role_confidence,
        "scan_segments": feature.role_meta.get("scan_segments", []),
        "tonal_field": {k: v for k, v in feature.tonal_field.items()
                        if k not in ("tonal_center_engine", "tonal_contract")},
        "tonal_consistency": in_field / duration if duration else None,
        "separator": feature.role_meta.get("separator", {}),
        "analysis_version": feature.analysis_version,
    }


def evaluate_calibration(labels: Sequence[Dict], predictions: Sequence[Dict], baseline: Dict | None = None) -> Dict:
    labels = validate_labels(list(labels))
    predictions_by_track = {track_identity(p["track"]): p for p in predictions}
    previous = {track_identity(p["track"]): p for p in (baseline or {}).get("tracks", [])}
    rows = []
    correct = {"mode": 0, "tonic": 0, "full_key": 0}
    evaluated = {"mode": 0, "tonic": 0, "full_key": 0}
    failure_count = regression_count = missing_count = error_count = forced_count = ambiguous_count = 0
    confidence = []
    for label in labels:
        identity = track_identity(label["track"])
        prediction = predictions_by_track.get(identity, {"track": label["track"], "status": "MISSING_AUDIO"})
        row = {**label, **prediction, "regressions": []}
        status = prediction.get("status", "OK")
        available = status == "OK" and prediction.get("detected_mode") in ("major", "minor")
        if not available:
            missing_count += status == "MISSING_AUDIO"
            error_count += status != "MISSING_AUDIO"
        for field in ("mode", "tonic"):
            expected = label.get(f"expected_{field}")
            if expected is None:
                result = "NOT_LABELED"
            elif not available:
                result = status if status != "OK" else "ERROR"
            else:
                actual = prediction.get(f"detected_{field}")
                ok = (tonic_pc(actual) == tonic_pc(expected) if field == "tonic" else actual == expected)
                result = "PASS" if ok else "FAIL"
                evaluated[field] += 1
                correct[field] += bool(ok)
            row[f"{field}_result"] = result
            if result == "FAIL" and previous.get(identity, {}).get(f"{field}_result") == "PASS":
                row["regressions"].append(field)
        both = label.get("expected_mode") is not None and label.get("expected_tonic") is not None
        if both and available:
            evaluated["full_key"] += 1
            correct["full_key"] += row["mode_result"] == row["tonic_result"] == "PASS"
            row["full_key_result"] = "PASS" if row["mode_result"] == row["tonic_result"] == "PASS" else "FAIL"
        else:
            row["full_key_result"] = "NOT_LABELED" if not both else status
        mismatch = "FAIL" in (row["mode_result"], row["tonic_result"])
        failure_count += mismatch
        regression_count += bool(row["regressions"])
        if available:
            confidence.append(float(prediction.get("confidence", 0.)))
            forced_count += bool(prediction.get("forced_mode"))
            ambiguous_count += bool(prediction.get("ambiguous", False))
            if prediction.get("has_tonal_evidence") is False:
                row["quality_warning"] = "No reliable tonal evidence"
            unresolved = [field for field in ("mode", "tonic")
                          if label.get(f"expected_{field}") is not None
                          and prediction.get(f"ambiguous_{field}", prediction.get("ambiguous", False))]
            row["unresolved_labeled_fields"] = unresolved
        rows.append(row)
    evidence_missing = sum(bool(r.get("quality_warning")) for r in rows)
    unresolved_count = sum(bool(r.get("unresolved_labeled_fields")) for r in rows)
    passed = bool(labels) and not any((failure_count, missing_count, error_count, forced_count,
                                      evidence_missing, unresolved_count))
    metrics = {
        **{f"{key}_accuracy": correct[key] / evaluated[key] if evaluated[key] else None for key in correct},
        "correct": correct, "evaluated": evaluated,
        "labeled_tracks": len(labels), "analyzed_tracks": len(confidence),
        "missing_audio_count": missing_count, "error_count": error_count,
        "failed_track_count": failure_count, "regression_count": regression_count,
        "forced_mode_count": forced_count, "ambiguous_track_count": ambiguous_count,
        "unresolved_labeled_count": unresolved_count,
        "mean_tonal_confidence": sum(confidence) / len(confidence) if confidence else None,
    }
    return {"schema": "pcm-calibration-v1", "engine_version": "0.5.2",
            "generated_at": datetime.now(timezone.utc).isoformat(),
            "quality_gate": "PASS_FOR_AVAILABLE_LABELS" if passed else "FAIL_OR_INCOMPLETE",
            "passed": passed, "metrics": metrics, "tracks": rows}


def format_report(report: Dict) -> str:
    m = report["metrics"]
    percent = lambda v: "NOT EVALUATED" if v is None else f"{float(v):.1%}"
    lines = ["# PCM 0.5.2 — Calibration", "",
             f"Quality gate: {report['quality_gate']}",
             f"Analyzed: {m['analyzed_tracks']}/{m['labeled_tracks']}",
             f"Mode accuracy: {percent(m['mode_accuracy'])} (n={m['evaluated']['mode']})",
             f"Tonic accuracy: {percent(m['tonic_accuracy'])} (n={m['evaluated']['tonic']})",
             f"Full-key accuracy: {percent(m['full_key_accuracy'])} (n={m['evaluated']['full_key']})",
             f"Mean tonal confidence (heuristic): {percent(m['mean_tonal_confidence'])}",
             f"Ambiguous: {m['ambiguous_track_count']} · regressions: {m['regression_count']} · "
             f"missing audio: {m['missing_audio_count']} · errors: {m['error_count']}", "",
             "Labels are evaluation references; the inference engine never receives them.",
             "The 12 tonic supports and conditional mode scores are heuristic, not calibrated accuracy.", ""]
    for row in report["tracks"]:
        lines.extend([f"## {row['track']}", "",
                      f"Ground truth: mode={row.get('expected_mode') or 'UNKNOWN'}, tonic={row.get('expected_tonic') or 'UNKNOWN'}",
                      f"Mode: {row['mode_result']} · Tonic: {row['tonic_result']} · Full key: {row['full_key_result']}"])
        if row.get("detected_mode"):
            lines.extend([f"Selected: {row.get('detected_tonic')} {row['detected_mode']}",
                          f"Tempo: {row.get('tempo_bpm')} BPM · Confidence: {percent(row.get('confidence'))}",
                          f"Ambiguous: {row.get('ambiguous')} · Forced mode: {row.get('forced_mode', False)}", "",
                          "| Tonic | Support |", "|---|---:|"])
            engine = row.get("engine", {})
            for candidate in engine.get("tonic_candidates", []):
                lines.append(f"| {candidate['tonic']} | {candidate['support']:.4f} |")
            lines.extend(["", "Tonic evidence: " + json.dumps(engine.get("tonic_evidence", {}), ensure_ascii=False),
                          "Mode evidence: " + json.dumps(engine.get("mode_diagnostics", {}), ensure_ascii=False),
                          "Lead: " + json.dumps({k:v for k,v in row.get("lead", {}).items() if k != "diagnostics"}),
                          "Groove: " + json.dumps(row.get("groove", {})),
                          f"Tonal consistency (extracted F0): {percent(row.get('tonal_consistency'))}"])
        if row.get("error"):
            lines.append("Error: " + row["error"])
        if row.get("regressions"):
            lines.append("REGRESSION: " + ", ".join(row["regressions"]))
        if row.get("unresolved_labeled_fields"):
            lines.append("QUALITY GATE: unresolved " + ", ".join(row["unresolved_labeled_fields"]))
        lines.append("")
    return "\n".join(lines)


def run_calibration(files: Sequence[str | Path], labels_path: str | Path, cache_root: str | Path,
                    output_dir: str | Path, analysis: str = "neural", scan_seconds: float = 90.,
                    style_profile: str = "psytrance", mode_prior: str = "auto",
                    baseline_path: str | Path | None = None, log: Callable | None = None,
                    analyzer: Callable | None = None) -> Dict:
    labels = load_labels(ensure_labels(labels_path))
    baseline = json.loads(Path(baseline_path).read_text(encoding="utf-8")) if baseline_path else None
    predictions = []
    for label in labels:
        try:
            path = resolve_track(label, files)
            if path is None:
                predictions.append({"track": label["track"], "status": "MISSING_AUDIO"})
                if log:
                    log(f"{label['track']} · MISSING_AUDIO")
                continue
            if analyzer is None:
                from .source_analysis import analyze_source_aware
                analyze = analyze_source_aware
            else:
                analyze = analyzer
            if log:
                log(f"CALIBRATION · {label['track']}")
            # No expected labels or filenames are supplied as inference hints.
            feature = analyze(path, cache_root, mode=analysis, scan_seconds=scan_seconds,
                              style_profile=style_profile, mode_prior=mode_prior, log=log)
            predictions.append({"track": label["track"], "path": str(path), "status": "OK",
                                **feature_prediction(feature)})
        except Exception as exc:
            predictions.append({"track": label["track"], "status": "ERROR", "error": str(exc)})
    report = evaluate_calibration(labels, predictions, baseline)
    report["configuration"] = {"analysis": analysis, "scan_seconds": scan_seconds,
                                "style_profile": style_profile, "mode_prior": mode_prior,
                                "labels_sha256": hashlib.sha256(Path(labels_path).read_bytes()).hexdigest()}
    output = Path(output_dir)
    atomic_json(output / "tonal_report.json", report)
    (output / "tonal_report.md").write_text(format_report(report), encoding="utf-8")
    return report
