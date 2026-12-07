import {detect} from '@tonaljs/chord-detect';
import type {MidiNote} from './music-tools';

const names = ['C','Db','D','Eb','E','F','Gb','G','Ab','A','Bb','B'];
export function chordsAt(notes: MidiNote[], beat: number): string[] {
  const pitches = notes.filter(note => note.beat <= beat && beat < note.beat + note.length)
    .map(note => note.pitch).sort((a,b) => a-b);
  const classes = [...new Set(pitches.map(pitch => names[pitch % 12]))];
  return classes.length >= 3 ? detect(classes) : [];
}
