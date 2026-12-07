import test from 'node:test';
import assert from 'node:assert/strict';
import {renderPattern,chordNotes} from './src/pattern-engine.ts';
import {moveEvents} from './src/arrangement-edit.ts';
test('swing, duração e subdivisões permanecem na grade',()=>{
const s={active:true,probability:1,ratchets:2,velocity:92};
const notes=renderPattern([[s,s]],[36],10,.5,0);
assert.deepEqual(notes.map(n=>n.beat),[0,.125,.375,.5]);
assert.ok(notes.every(n=>n.pitch===36&&n.velocity===92&&n.length>0));
});
test('a inversão sobe a fundamental; mover seleção preserva distâncias',()=>{
assert.deepEqual(chordNotes(60,[0,4,7],1,0,1).map(n=>n.pitch),[64,67,72]);
assert.deepEqual(moveEvents([{id:'a',start:1,length:2},{id:'b',start:5,length:1}],['a','b'],-10).map(x=>x.start),[0,4]);});
