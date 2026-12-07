from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Callable, Dict, Optional

ENGINE_VERSION = "0.3.1"
AUDIO_SEPARATOR_VERSION = "0.45.0"
MODEL_FILENAME = "UVR-MDX-NET-Inst_HQ_3.onnx"


def _local_appdata() -> Path:
    base = os.getenv("LOCALAPPDATA")
    if base:
        return Path(base)
    return Path.home() / ".pcm"


def engine_root() -> Path:
    return _local_appdata() / "PersonalCompositionModel" / "turbo-engine"


def env_dir() -> Path:
    return engine_root() / "env"


def model_dir() -> Path:
    p = engine_root() / "models"
    p.mkdir(parents=True, exist_ok=True)
    return p


def marker_path() -> Path:
    return engine_root() / "engine.json"


def _venv_python() -> Path:
    if os.name == "nt":
        return env_dir() / "Scripts" / "python.exe"
    return env_dir() / "bin" / "python"


def _separator_cli() -> Path:
    if os.name == "nt":
        return env_dir() / "Scripts" / "audio-separator.exe"
    return env_dir() / "bin" / "audio-separator"


def _emit(log: Optional[Callable[[str], None]], message: str) -> None:
    if log:
        log(message)


def _run(
    cmd,
    log: Optional[Callable[[str], None]] = None,
    cwd: Optional[Path] = None,
    timeout: Optional[int] = None,
) -> tuple[int, str]:
    _emit(log, "$ " + " ".join(str(x) for x in cmd))
    proc = subprocess.Popen(
        [str(x) for x in cmd],
        cwd=str(cwd) if cwd else None,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
    )
    lines = []
    started = time.time()
    assert proc.stdout is not None
    while True:
        line = proc.stdout.readline()
        if line:
            line = line.rstrip()
            lines.append(line)
            _emit(log, line)
        elif proc.poll() is not None:
            break
        else:
            time.sleep(0.05)

        if timeout and time.time() - started > timeout:
            proc.kill()
            raise TimeoutError(f"Command exceeded {timeout}s")

    return int(proc.returncode or 0), "\n".join(lines)


def _find_python_launcher() -> list[str]:
    candidates = []
    if os.name == "nt":
        candidates.extend([
            ["py", "-3.10"],
            ["py", "-3.11"],
            ["py", "-3.12"],
            ["py", "-3.13"],
            ["python"],
        ])
    else:
        candidates.extend([["python3.10"], ["python3.11"], ["python3"], ["python"]])

    for candidate in candidates:
        try:
            r = subprocess.run(
                candidate + ["--version"],
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                timeout=10,
                creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
            )
            if r.returncode == 0:
                return candidate
        except Exception:
            continue
    raise RuntimeError(
        "Nenhum Python compatível foi encontrado para preparar o Turbo Engine. "
        "No Windows, use Python 3.10, 3.11, 3.12 ou 3.13."
    )


def read_status() -> Dict:
    marker = marker_path()
    cli = _separator_cli()
    py = _venv_python()

    if not marker.exists() or not cli.exists() or not py.exists():
        return {
            "ready": False,
            "backend": "none",
            "directml": False,
            "message": "Turbo Engine não preparado",
        }

    try:
        data = json.loads(marker.read_text(encoding="utf-8"))
    except Exception:
        data = {}

    # A marker from an older/broken setup must never be reported as ready.
    if data.get("engine_version") != ENGINE_VERSION:
        return {
            "ready": False,
            "backend": "none",
            "directml": False,
            "message": "Turbo Engine precisa de reparo/atualização",
        }

    data.setdefault("ready", True)
    data.setdefault("backend", "cpu")
    data.setdefault("directml", False)
    data.setdefault("message", "Turbo Engine pronto")
    return data


def prepare_engine(log: Optional[Callable[[str], None]] = None) -> Dict:
    root = engine_root()
    root.mkdir(parents=True, exist_ok=True)

    launcher = _find_python_launcher()
    _emit(log, "Preparando ambiente isolado do PCM Turbo Engine…")

    if not _venv_python().exists():
        code, _ = _run(launcher + ["-m", "venv", str(env_dir())], log=log, timeout=600)
        if code != 0:
            raise RuntimeError("Falha ao criar o ambiente do Turbo Engine.")

    py = _venv_python()
    code, _ = _run(
        [py, "-m", "pip", "install", "--upgrade", "pip", "setuptools", "wheel"],
        log=log,
        timeout=900,
    )
    if code != 0:
        raise RuntimeError("Falha ao preparar pip no Turbo Engine.")

    backend = "cpu"
    requested_directml = os.name == "nt"

    if requested_directml:
        _emit(log, "Tentando instalar backend DirectML para GPU integrada/AMD/NVIDIA no Windows…")
        code, _ = _run(
            [
                py,
                "-m",
                "pip",
                "install",
                "--prefer-binary",
                f"audio-separator[dml]=={AUDIO_SEPARATOR_VERSION}",
            ],
            log=log,
            timeout=2400,
        )
        if code == 0:
            backend = "dml"
        else:
            _emit(log, "DirectML não instalou corretamente. Aplicando fallback CPU…")

    if backend != "dml":
        code, _ = _run(
            [
                py,
                "-m",
                "pip",
                "install",
                "--prefer-binary",
                f"audio-separator[cpu]=={AUDIO_SEPARATOR_VERSION}",
            ],
            log=log,
            timeout=2400,
        )
        if code != 0:
            raise RuntimeError("Falha ao instalar audio-separator no Turbo Engine.")

    # audio-separator 0.45.0 can leave audioread absent in some Windows
    # dependency resolutions. Install it explicitly and validate the runtime
    # before writing the ready marker.
    code, _ = _run(
        [py, "-m", "pip", "install", "--prefer-binary", "audioread>=3.0.1"],
        log=log,
        timeout=600,
    )
    if code != 0:
        raise RuntimeError("Falha ao instalar a dependência audioread do Turbo Engine.")

    cli = _separator_cli()
    if not cli.exists():
        raise RuntimeError("audio-separator foi instalado, mas o executável não foi encontrado.")

    code, output = _run(
        [py, "-c", "import audioread; import audio_separator; print('PCM_TURBO_IMPORT_OK')"],
        log=log,
        timeout=180,
    )
    if code != 0 or "PCM_TURBO_IMPORT_OK" not in output:
        raise RuntimeError(
            "Turbo Engine foi instalado, mas falhou na validação de imports.\n" + output[-2000:]
        )

    directml = False
    try:
        code, output = _run([cli, "--env_info"], log=log, timeout=180)
        if code == 0:
            lowered = output.lower()
            directml = (
                "dmlexecutionprovider" in lowered
                or "directml is available" in lowered
                or "onnxruntime has dml" in lowered
            )
    except Exception:
        directml = False

    if backend == "dml" and not directml:
        _emit(
            log,
            "Pacotes DirectML foram instalados, mas o provider não ficou disponível. "
            "O PCM usará CPU automaticamente.",
        )
        backend = "cpu"

    status = {
        "ready": True,
        "engine_version": ENGINE_VERSION,
        "audio_separator_version": AUDIO_SEPARATOR_VERSION,
        "backend": backend,
        "directml": directml,
        "model": MODEL_FILENAME,
        "message": "Turbo Engine pronto · DirectML" if directml else "Turbo Engine pronto · CPU",
    }
    marker_path().write_text(json.dumps(status, indent=2), encoding="utf-8")
    return status


def reset_engine() -> None:
    root = engine_root()
    if root.exists():
        shutil.rmtree(root, ignore_errors=True)


def separate_vocals_instrumental(
    input_wav: str | Path,
    output_dir: str | Path,
    log: Optional[Callable[[str], None]] = None,
) -> Dict:
    status = read_status()
    if not status.get("ready"):
        raise RuntimeError(
            "Turbo Engine ainda não foi preparado. Use o botão PREPARAR TURBO ENGINE primeiro."
        )

    cli = _separator_cli()
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)

    lead = output_dir / "lead.wav"
    instrumental = output_dir / "instrumental.wav"
    for p in (lead, instrumental):
        if p.exists():
            p.unlink()

    custom_names = json.dumps({"Vocals": "lead", "Instrumental": "instrumental"})
    cmd = [
        cli,
        str(input_wav),
        "--model_filename",
        MODEL_FILENAME,
        "--output_format",
        "WAV",
        "--output_dir",
        output_dir,
        "--model_file_dir",
        model_dir(),
        "--sample_rate",
        "22050",
        "--use_soundfile",
        "--mdx_segment_size",
        "128",
        "--mdx_overlap",
        "0.10",
        "--mdx_batch_size",
        "1",
        "--custom_output_names",
        custom_names,
    ]

    if status.get("directml"):
        cmd.append("--use_directml")

    started = time.time()
    code, output = _run(cmd, log=log, timeout=3600)
    elapsed = time.time() - started

    if code != 0:
        raise RuntimeError("Turbo separation falhou. Última saída:\n" + output[-2500:])

    if not lead.exists() or not instrumental.exists():
        wavs = list(output_dir.glob("*.wav"))
        for p in wavs:
            name = p.name.lower()
            if "vocal" in name and not lead.exists():
                p.replace(lead)
            elif "instrument" in name and not instrumental.exists():
                p.replace(instrumental)

    if not lead.exists() or not instrumental.exists():
        raise RuntimeError(
            "A separação terminou, mas os stems esperados não foram localizados."
        )

    return {
        "lead": str(lead),
        "instrumental": str(instrumental),
        "elapsed_s": round(elapsed, 2),
        "backend": "directml" if status.get("directml") else "cpu",
        "model": MODEL_FILENAME,
    }
