#!/usr/bin/env python3
"""Own deterministic PCM16 stereo fixture; standard library only. Not a real song."""
import math, pathlib, struct, sys, wave
out, seconds = pathlib.Path(sys.argv[1]), float(sys.argv[2])
assert 0 < seconds <= 600
assert not out.exists(), 'Use a new fixture path'
out.parent.mkdir(parents=True, exist_ok=True)
with wave.open(str(out), 'wb') as wav:
    wav.setparams((2,2,44100,0,'NONE','not compressed'))
    data=bytearray()
    for i in range(round(seconds*44100)):
        t=i/44100
        x=.16*math.sin(math.tau*55*t)*math.exp(-22*(t%.5))+.09*math.sin(math.tau*82.41*t)
        for side in [-1,1]:
            data.extend(struct.pack('<h',round((x+side*.025*math.sin(math.tau*370*t))*32767)))
        if len(data)>=65536: wav.writeframesraw(data); data.clear()
    wav.writeframesraw(data)
