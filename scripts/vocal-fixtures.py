#!/usr/bin/env python3
"""Original synthetic QA only; no recordings or third-party copyrighted audio."""
import math,wave,random,struct,json,sys,os
from pathlib import Path
out=Path(sys.argv[1] if len(sys.argv)>1 else "qa-output/vocal-fixtures");out.mkdir(parents=True,exist_ok=True)
sr=48000;seconds=8;random.seed(1003)
def envelope(t):
    for start,end,level in [(.35,1.7,.45),(2.,3.1,1.),(3.5,5.7,.7),(6.1,7.65,.4)]:
        if start<=t<=end:return level*min(1,(t-start)/.04,(end-t)/.08)*(.83+.17*math.sin(t*5.13))
    return 0
def voice(t,f):
    if t<0:return 0
    e=envelope(t)
    x=.12*e*(math.sin(math.tau*f*t)+.25*math.sin(math.tau*f*2*t)+.12*math.sin(math.tau*f*4*t))
    if 1.1<t<1.22 or 4.6<t<4.75:x+=.09*math.sin(math.tau*6200*t)
    if .34<t<.4:x+=.13*math.sin(math.tau*70*t)*math.sin(math.pi*(t-.34)/.06)**2
    return x+.006+.0008*math.sin(math.tau*50*t)+.0008*(random.random()*2-1)
files=[]
for name,offset,f in [("Lead",0,225),("Double L",.12,225.5),("Double R",-.08,224.5),("Harmony",.06,283.5),("Instrumental",0,225)]:
    file=out/(name.replace(" ","-")+".wav")
    samples=bytearray()
    for n in range(sr*seconds):
        t=n/sr
        x=voice(t-offset,f) if name!="Instrumental" else .06*envelope(t)*math.sin(math.tau*225*t)+.04*math.sin(math.tau*1800*t)
        samples.extend(struct.pack('<h',round(max(-.99,min(.99,x))*32767)))
    # Publish complete fixtures, including their finalized RIFF headers, before QA.
    with file.open('wb')as stream:
        with wave.open(stream,'wb')as w:
            w.setparams((1,2,sr,0,'NONE','not compressed'))
            w.writeframes(samples)
        stream.flush();os.fsync(stream.fileno())
    with wave.open(str(file))as w:
        assert w.getnframes()==sr*seconds and len(w.readframes(sr*seconds))==len(samples)
    files.append(str(file.resolve()))
(out/'files.json').write_text(json.dumps(files))
(out/'LICENSE.txt').write_text("Synthetic signals generated specifically for StemPilot QA. CC0. No voice identity or recordings.\n")
print(json.dumps(files))
