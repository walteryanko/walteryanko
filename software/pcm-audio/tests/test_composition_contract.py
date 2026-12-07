from pathlib import Path
import tempfile
import unittest

from mido import MidiFile

from pcm.composer import compose_to_midi
from pcm.style_model import build_style_model
from pcm.style_aware import finalize_v05_model
import test_model


def model_without_snares():
    song=test_model.PCMTests().sample()
    song.rhythm_pattern["snare"]={}
    return finalize_v05_model(build_style_model([song],"Yanko"),[song],"psytrance")


class CompositionContractTests(unittest.TestCase):
    def test_all_pitched_midi_roles_obey_one_contract_with_no_unlearned_chromatic_notes(self):
        model=model_without_snares()
        with tempfile.TemporaryDirectory() as td:
            for key,mode in (("A","minor"),("F#","minor"),("A","major")):
                with self.subTest(key=key,mode=mode):
                    path=Path(td)/f"{key}-{mode}.mid"
                    info=compose_to_midi(model,path,key=key,mode=mode,bars=16,seed=6734,tonal_lock_strength=.3)
                    contract=info["tonal_contract"]
                    allowed=set(contract["allowed_pitch_classes"])
                    self.assertEqual(contract["chromatic_allowance"],0.)
                    roles=set()
                    for track in MidiFile(path).tracks:
                        name=next((m.name for m in track if m.type=="track_name"),"")
                        for msg in track:
                            if msg.type=="note_on" and msg.velocity>0 and msg.channel!=9:
                                roles.add(name)
                                self.assertIn(msg.note%12,allowed)
                    self.assertTrue({"Harmony","Bass DNA","Lead DNA","Texture DNA"}.issubset(roles))

    def test_bass_avoids_kick_start_and_ends_before_next_kick(self):
        model=model_without_snares()
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/"groove.mid"
            compose_to_midi(model,path,key="A",mode="minor",bars=16,seed=7321,tonal_lock_strength=1.)
            midi=MidiFile(path)
            bass_track=next(t for t in midi.tracks if any(m.type=="track_name" and m.name=="Bass DNA" for m in t))
            starts={};count=0;absolute=0
            for msg in bass_track:
                absolute+=msg.time;beat=absolute/midi.ticks_per_beat
                if msg.type=="note_on" and msg.velocity>0:
                    self.assertNotAlmostEqual(beat%1.,0.,places=2)
                    starts[msg.note]=beat;count+=1
                if msg.type=="note_off" or (msg.type=="note_on" and msg.velocity==0):
                    start=starts.pop(msg.note,None)
                    if start is not None:
                        self.assertLessEqual(beat,int(start)+1.+1./midi.ticks_per_beat)
            self.assertGreater(count,64)

    def test_no_pop_snare_is_invented_when_catalog_has_none(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/"no-snare.mid"
            compose_to_midi(model_without_snares(),path,bars=16,seed=124)
            hits=[m for t in MidiFile(path).tracks for m in t if m.type=="note_on" and m.velocity>0 and m.channel==9]
            self.assertFalse(any(m.note in (38,40) for m in hits))
            self.assertGreater(sum(m.note==36 for m in hits),50)

    def test_low_phase_confidence_histograms_do_not_reproduce_displaced_user_midi_grid(self):
        model=model_without_snares()
        model["kick_bass_dna"].update({
            "four_on_floor_score":.27,"phase_confidence":0.,"bass_avoids_kick_score":0.,
            "rolling_bass_score":.78,"median_bass_duration_beats":.2583,
            "kick_steps":{"0":32,"4":32,"7":32,"8":32},
            "bass_steps":{str(i):32 for i in (1,2,3,6,7,8,9,10,11,13,14,15)}})
        with tempfile.TemporaryDirectory() as td:
            for seed in range(375970,375975):
                path=Path(td)/f"{seed}.mid"
                info=compose_to_midi(model,path,key="D",mode="minor",bars=32,seed=seed)
                midi=MidiFile(path);kicks=[];bass=[]
                for track in midi.tracks:
                    name=next((m.name for m in track if m.type=="track_name"),"")
                    absolute=0;active={}
                    for msg in track:
                        absolute+=msg.time;beat=absolute/midi.ticks_per_beat
                        if msg.type=="note_on" and msg.velocity:
                            if msg.channel==9 and msg.note==36:kicks.append(beat)
                            if name=="Bass DNA":
                                self.assertNotIn(msg.note,active, "Same-pitch note-on overlaps previous note")
                                active[msg.note]=beat
                        elif msg.type in ("note_off","note_on") and name=="Bass DNA":
                            start=active.pop(msg.note,None)
                            if start is not None:bass.append((start,beat))
                self.assertEqual(set(round(k*4)%16 for k in kicks),{0,4,8,12})
                self.assertEqual(len(kicks),128)
                self.assertTrue(bass)
                for a,b in bass:
                    self.assertFalse(any(a<=k<b for k in kicks))
                self.assertEqual(info["rhythm_contract"]["kick_steps"],[0,4,8,12])

    def test_rejected_bass_does_not_contaminate_joint_kick_bass_dna(self):
        good=test_model.PCMTests().sample(); bad=test_model.PCMTests().sample()
        bad.role_confidence["bass"]=.11
        bad.kick_bass_pattern.update({"bass_steps":{"0":9999},"bass_avoids_kick_score":0.,
                                     "rolling_bass_score":0.,"median_bass_duration_beats":4.})
        model=finalize_v05_model(build_style_model([good,bad],"Yanko"),[good,bad],"psytrance")
        kb=model["kick_bass_dna"]
        self.assertNotIn("0",kb["bass_steps"])
        self.assertEqual(kb["coupling_sample_count"],1)
        self.assertEqual(kb["rolling_bass_score"],good.kick_bass_pattern["rolling_bass_score"])
        self.assertEqual(kb["median_bass_duration_beats"],good.kick_bass_pattern["median_bass_duration_beats"])

    def test_rejected_rhythm_does_not_contaminate_kick_or_percussion_dna(self):
        good=test_model.PCMTests().sample();bad=test_model.PCMTests().sample()
        bad.role_confidence["rhythm"]=.1
        bad.kick_bass_pattern["kick_steps"]={"7":9999}
        bad.rhythm_pattern.update({"snare":{"1":9999},"hat":{"1":9999}})
        model=finalize_v05_model(build_style_model([good,bad],"Yanko"),[good,bad],"psytrance")
        self.assertNotIn("7",model["kick_bass_dna"]["kick_steps"])
        self.assertNotIn("1",model["style_dna"]["rhythm"]["snare_steps"])
        self.assertEqual(model["kick_bass_dna"]["rhythm_sample_count"],1)


if __name__=="__main__":
    unittest.main()
