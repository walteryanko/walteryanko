from __future__ import annotations

from pathlib import Path
from typing import Dict
import json

DEFAULT_PROJECT = {
    "name": "Pai - Personal Composition Model",
    "audio_files": [],
    "last_model": None,
}


def load_project(path: str | Path) -> Dict:
    p = Path(path)
    if not p.exists():
        return dict(DEFAULT_PROJECT)
    return json.loads(p.read_text(encoding="utf-8"))


def save_project(project: Dict, path: str | Path) -> None:
    p = Path(path)
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(project, ensure_ascii=False, indent=2), encoding="utf-8")
