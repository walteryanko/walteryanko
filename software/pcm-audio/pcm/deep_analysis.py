from __future__ import annotations

from pathlib import Path
from typing import Dict


def basic_pitch_available() -> bool:
    try:
        import basic_pitch  # noqa: F401
        return True
    except Exception:
        return False


def transcribe_with_basic_pitch(audio_path: str | Path, output_dir: str | Path) -> Dict:
    """Optional deep transcription. Kept out of the core dependency set on purpose."""
    if not basic_pitch_available():
        raise RuntimeError(
            "Basic Pitch is not installed. Install the optional deep-analysis dependencies first."
        )
    from basic_pitch.inference import predict_and_save

    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    predict_and_save(
        [str(audio_path)],
        str(output_dir),
        save_midi=True,
        sonify_midi=False,
        save_model_outputs=False,
        save_notes=True,
    )
    return {"audio": str(audio_path), "output_dir": str(output_dir)}
