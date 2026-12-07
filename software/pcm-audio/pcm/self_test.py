"""Smoke-test actual packaged DSP imports, MIDI writer and all Tk tabs."""
from pathlib import Path
import tempfile
import traceback

import numpy as np
import soundfile as sf

from .calibration import atomic_json, ensure_labels, evaluate_calibration, resolve_track
from .composer import compose_to_midi
from .source_analysis import analyze_source_aware
from .style_aware import finalize_v05_model
from .style_model import build_style_model


def run_self_test(output_path: str | Path, app_factory) -> int:
    output_path=Path(output_path)
    result={"version":"0.5.3","passed":False,"checks":{}}
    app=None
    try:
        with tempfile.TemporaryDirectory() as td:
            td=Path(td);sr=22050;t=np.arange(sr*3)/sr
            audio=(.4*np.sin(2*np.pi*55.*t)
                   +sum(.12*np.sin(2*np.pi*hz*t) for hz in (110.,130.8128,164.8138))).astype(np.float32)
            source=td/"synthetic-reference.wav";sf.write(source,audio,sr)
            feature=analyze_source_aware(source,td/"cache",mode="dsp",mode_prior="mostly_minor")
            assert feature.analysis_version=="0.5.3"
            assert feature.mode=="minor"
            assert feature.tonic_pc==9
            result["checks"]["packaged_audio_analysis"]={"tonic":feature.tonic,"mode":feature.mode,
                "candidates":len(feature.tonal_field["tonal_center_engine"]["tonic_candidates"])}
            model=finalize_v05_model(build_style_model([feature],"Synthetic verification"),[feature],"psytrance")
            output=td/"test.mid"
            info=compose_to_midi(model,output,key="A",mode="minor",bars=8,seed=123)
            assert output.stat().st_size>0 and info["tonal_contract"]["mode"]=="minor"
            result["checks"]["packaged_midi_composition"]=True
            labels=ensure_labels(td/"labels.json")
            assert len(__import__("json").loads(labels.read_text()))==0
            absent=evaluate_calibration([{ "track":"absent.wav", "expected_mode":"minor"}],[])
            assert not absent["passed"] and absent["metrics"]["mode_accuracy"] is None
            result["checks"]["bundled_partial_calibration_labels"]=True
            prefixed=td/"Yanko - Fixture-A.wav";prefixed.touch()
            assert resolve_track({"track":"Fixture-A.wav"},[prefixed])==prefixed.resolve()
            unresolved=evaluate_calibration([{ "track":"a.wav", "expected_mode":"minor"}],
                [{"track":"a.wav","detected_tonic":"A","detected_mode":"minor","ambiguous_mode":True}])
            assert not unresolved["passed"]
            result["checks"]["artist_prefix_and_ambiguous_mode_gate"]=True
        app=app_factory()
        app.update()
        assert len(app.notebook.tabs())==5
        for tab in app.notebook.tabs():
            app.notebook.select(tab);app.update()
        app.notebook.select(app.diagnostics_tab);app.update()
        result["checks"]["gui_tabs"]=list(app.notebook.tab(tab,"text") for tab in app.notebook.tabs())
        result["checks"]["gui_prior"]=app.mode_prior_var.get()
        result["passed"]=True
    except Exception:
        result["error"]=traceback.format_exc()
    finally:
        if app is not None:
            app.destroy()
        atomic_json(output_path,result)
    return 0 if result["passed"] else 1
