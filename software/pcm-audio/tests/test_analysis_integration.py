import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import librosa
import numpy as np
import soundfile as sf

from pcm.source_analysis import analyze_source_aware, _source_cache_key, _stem_cache_key, _extract_bass_events
from pcm.style_aware import (_smooth_optional_midis, extract_monophonic_candidate,
                              rhythm_pattern_style_aware, build_kick_bass_pattern)
from test_tonal_center import synth_triad


class AnalysisIntegrationTests(unittest.TestCase):
    def test_full_dsp_pipeline_keeps_major_with_mostly_minor_prior(self):
        sr=22050;t=np.arange(sr*3)/sr
        audio=(.4*np.sin(2*np.pi*55*t)+sum(.12*np.sin(2*np.pi*hz*t)
               for hz in (110.,138.5913,164.8138))).astype(np.float32)
        with tempfile.TemporaryDirectory() as td:
            td=Path(td);path=td/"anonymous-major.wav";sf.write(path,audio,sr)
            f=analyze_source_aware(path,td/"cache",mode="dsp",mode_prior="mostly_minor")
            self.assertEqual((f.tonic_pc,f.mode),(9,"major"))
            self.assertGreater(f.tonal_field["tonal_center_engine"]["mode_confidence"],.6)

    def test_feature_prior_invalidates_only_features_and_stem_key_matches_v05(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "audio.wav";p.write_bytes(b"test")
            stat = p.stat()
            old = f"{p.resolve()}|{stat.st_size}|{stat.st_mtime_ns}|neural|90.00|psytrance|v05"
            self.assertEqual(_stem_cache_key(p, "neural", 90., "psytrance"), hashlib.sha256(old.encode()).hexdigest())
            keys = [_source_cache_key(p, "neural", 90., "psytrance", prior)
                    for prior in ("auto", "mostly_minor", "balanced")]
            self.assertEqual(keys[0], keys[1])
            self.assertNotEqual(keys[0], keys[2])
            old_feature = f"{p.resolve()}|{stat.st_size}|{stat.st_mtime_ns}|neural|90.00|psytrance|v051"
            self.assertNotEqual(keys[0], hashlib.sha256(old_feature.encode()).hexdigest())

    def test_neural_pipeline_reuses_exact_persistent_stems_then_feature_cache(self):
        sr=22050
        with tempfile.TemporaryDirectory() as td:
            td = Path(td)
            audio = synth_triad(45, "minor", seconds=3.)
            path = td/"anonymous.wav";sf.write(path,audio,sr)
            cache=td/"cache"
            stem_root=cache/"v05-stems"/_stem_cache_key(path,"neural",90.,"psytrance")
            stem_root.mkdir(parents=True)
            lead=np.zeros_like(audio)
            for i, midi in enumerate((69,72,76,69,72,69)):
                a=int(i*.5*sr);n=min(int(.38*sr),len(lead)-a)
                t=np.arange(n)/sr;hz=440.*2**((midi-69)/12)
                lead[a:a+n]=.2*np.sin(2*np.pi*hz*t)
            sf.write(stem_root/"aligned_scan.wav",audio,sr)
            sf.write(stem_root/"instrumental.wav",audio,sr)
            sf.write(stem_root/"lead.wav",lead,sr)
            before={p.name:(p.read_bytes(),p.stat().st_mtime_ns) for p in stem_root.glob("*.wav")}
            with patch("pcm.turbo_engine.separate_vocals_instrumental",side_effect=AssertionError("MDX must not run")):
                first=analyze_source_aware(path,cache,mode="neural",mode_prior="mostly_minor")
                second=analyze_source_aware(path,cache,mode="neural",mode_prior="mostly_minor")
            self.assertEqual(first.role_meta["separator"]["backend"],"persistent-cache")
            self.assertEqual(first.analysis_version,"0.5.3")
            self.assertEqual((first.tonic_pc,first.mode),(9,"minor"))
            self.assertEqual(len(first.tonal_field["tonal_center_engine"]["tonic_candidates"]),12)
            self.assertEqual(first.to_dict(),second.to_dict())
            after={p.name:(p.read_bytes(),p.stat().st_mtime_ns) for p in stem_root.glob("*.wav")}
            self.assertEqual(before,after)

    def test_lead_quality_is_independent_of_proposed_key_and_keeps_semitones(self):
        sr=22050;hop=512
        midi=np.array([69]*24+[70]*24+[None]*8,dtype=object)
        f0=np.array([float(librosa.midi_to_hz(n)) if n is not None else np.nan for n in midi])
        voiced=np.isfinite(f0);prob=np.where(voiced,.95,0.)
        signal=np.ones(sr*2,dtype=np.float32)*.1
        with patch("librosa.pyin",return_value=(f0,voiced,prob)):
            a=extract_monophonic_candidate(signal,sr,9,"minor",hop)
            b=extract_monophonic_candidate(signal,sr,2,"minor",hop)
        self.assertEqual(a[0],b[0]);self.assertEqual(a[1],b[1])
        self.assertEqual([e["midi"] for e in a[0]],[69,70])
        self.assertNotEqual(a[2]["tonal_consistency"],b[2]["tonal_consistency"])

    def test_isolated_octave_error_corrected_but_real_leap_preserved(self):
        self.assertEqual(_smooth_optional_midis([60,60,72,60,60]),[60]*5)
        self.assertEqual(_smooth_optional_midis([60,72,72,72,60]),[60,72,72,72,60])
        self.assertEqual(_smooth_optional_midis([60,61,61,60]),[60,61,61,60])

    def test_bass_ambiguity_has_less_than_perfect_confidence(self):
        sr=22050; pitches=np.zeros((5,40));mags=np.zeros_like(pitches)
        pitches[1,:]=110.;pitches[3,:]=146.8;mags[1,:]=1.;mags[3,:]=.9
        with patch("librosa.piptrack",return_value=(pitches,mags)), patch("librosa.onset.onset_detect",return_value=[]):
            events,confidence=_extract_bass_events(np.ones(sr,dtype=np.float32)*.1,sr)
        self.assertTrue(events)
        self.assertLess(confidence,.9)
        self.assertGreater(confidence,.3)

    def test_actual_four_on_floor_extraction_does_not_invent_hats_from_filter_leakage(self):
        sr=22050;bpm=140.;beats=16;seconds=beats*60/bpm
        y=np.zeros(int(seconds*sr),dtype=np.float32)
        for i in range(beats):
            a=int(i*60/bpm*sr);t=np.arange(int(.12*sr))/sr
            k=.7*np.sin(2*np.pi*(60*t+8*(1-np.exp(-30*t))))*np.exp(-30*t)
            n=min(len(k),len(y)-a);y[a:a+n]+=k[:n]
        rhythm,conf=rhythm_pattern_style_aware(y,sr,bpm)
        self.assertGreater(rhythm["four_on_floor_score"],.95)
        self.assertTrue(set(map(int,rhythm["kick"])).issubset({0,4,8,12}))
        self.assertFalse(rhythm["hat"])
        self.assertFalse(rhythm["snare"])
        self.assertGreater(conf,.65)

    def test_kick_bass_grid_and_duration_are_measured(self):
        bpm=140.;step_s=60/bpm/4
        events=[{"midi":33,"start_s":step*step_s,"duration_s":.8*step_s}
                for step in range(16) if step%4]
        result=build_kick_bass_pattern({"kick":{"0":1,"4":1,"8":1,"12":1},"four_on_floor_score":1.},events,bpm)
        self.assertEqual(result["bass_avoids_kick_score"],1.)
        self.assertEqual(result["rolling_bass_score"],1.)
        self.assertAlmostEqual(result["median_bass_duration_beats"],.2,places=3)

    @staticmethod
    def kick_audio(offset=.075, bpm=140., beats=32):
        sr=22050; period=60./bpm
        y=np.zeros(int((beats*period+.25)*sr),dtype=np.float32)
        for i in range(beats):
            a=int((i*period+offset)*sr); t=np.arange(int(.12*sr))/sr
            kick=.7*np.sin(2*np.pi*(60*t+8*(1-np.exp(-30*t))))*np.exp(-30*t)
            y[a:a+len(kick)]+=kick
        return y,sr

    def test_real_kick_audio_with_start_offset_has_correct_phase(self):
        for offset in (.035,.075,.16):
            with self.subTest(offset=offset):
                y,sr=self.kick_audio(offset)
                rhythm,_=rhythm_pattern_style_aware(y,sr,140.)
                self.assertGreater(rhythm["four_on_floor_score"],.95)
                self.assertEqual(set(map(int,rhythm["kick"])),{0,4,8,12})

    def test_observed_beats_correct_rounded_tempo_drift(self):
        bpm=143.3; period=60./bpm; offset=.075
        y,sr=self.kick_audio(offset,bpm=bpm,beats=80)
        beats=np.round((np.arange(80)*period+offset)*sr/512).astype(int)
        rhythm,_=rhythm_pattern_style_aware(y,sr,140.,beat_frames=beats)
        self.assertGreater(rhythm["four_on_floor_score"],.95)
        self.assertEqual(set(map(int,rhythm["kick"])),{0,4,8,12})

    def test_bass_quantization_shares_offset_kick_grid(self):
        bpm=140.;period=60./bpm; offset=.075
        y,sr=self.kick_audio(offset,bpm)
        rhythm,_=rhythm_pattern_style_aware(y,sr,bpm)
        events=[{"midi":33,"start_s":offset+step*period/4.,"duration_s":period*.2}
                for step in range(16) if step%4]
        result=build_kick_bass_pattern(rhythm,events,bpm)
        self.assertGreater(result["bass_avoids_kick_score"],.98)
        self.assertEqual(result["rolling_bass_score"],1.)

    def test_excerpt_boundaries_reset_phase_without_reseparating_audio(self):
        bpm=140.;period=60./bpm;sr=22050;beats=16;n=int(beats*period*sr)
        pieces=[]
        for offset in (.075,.16):
            signal,_=self.kick_audio(offset,bpm,beats)
            pieces.append(signal[:n])
        scan=np.concatenate(pieces)
        rhythm,_=rhythm_pattern_style_aware(scan,sr,bpm,
            scan_segments=[{"duration_s":n/sr,"bars":4},{"duration_s":n/sr,"bars":4}])
        self.assertGreater(rhythm["four_on_floor_score"],.95)
        self.assertEqual(len(rhythm["grid"]["segments"]),2)

    def test_sparse_kick_leakage_does_not_mean_kicks_on_every_bass_step(self):
        bpm=140.;step_s=60/bpm/4
        kick={str(i):100 if i%4==0 else 1 for i in range(16)}
        events=[{"midi":33,"start_s":i*step_s,"duration_s":.8*step_s} for i in range(16) if i%4]
        result=build_kick_bass_pattern({"kick":kick},events,bpm)
        self.assertGreater(result["bass_avoids_kick_score"],.98)


if __name__=="__main__":
    unittest.main()
