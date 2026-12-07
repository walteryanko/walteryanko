from __future__ import annotations

import argparse
from pathlib import Path

from .calibration import SUPPORTED_AUDIO, format_report, resource_path, run_calibration


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="PCM tonal calibration; partial labels do not enter inference")
    parser.add_argument("--corpus", type=Path, nargs="+", required=True, help="Audio files or folders (recursive)")
    parser.add_argument("--labels", type=Path, default=resource_path("tonal_labels.json"))
    parser.add_argument("--cache", type=Path, default=Path("data/source-cache"))
    parser.add_argument("--output", type=Path, default=Path("data/diagnostics"))
    parser.add_argument("--analysis", choices=("neural", "dsp"), default="neural")
    parser.add_argument("--scan", type=float, default=90.)
    parser.add_argument("--style", choices=("psytrance", "general"), default="psytrance")
    parser.add_argument("--mode-prior", choices=("auto", "mostly_minor", "minor_only", "balanced"), default="auto")
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--strict", action="store_true", help="Return exit code 2 for failures or missing audio")
    args = parser.parse_args(argv)
    files = []
    for path in args.corpus:
        candidates = [path] if path.is_file() else path.rglob("*") if path.is_dir() else []
        files.extend(p for p in candidates if p.is_file() and p.suffix.lower() in SUPPORTED_AUDIO)
    report = run_calibration(sorted(set(files)), args.labels, args.cache, args.output,
                             analysis=args.analysis, scan_seconds=args.scan, style_profile=args.style,
                             mode_prior=args.mode_prior, baseline_path=args.baseline)
    print(format_report(report))
    return 2 if args.strict and not report["passed"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
