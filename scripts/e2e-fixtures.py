"""Original synthetic stems, written in blocks; no commercial audio."""
import pathlib,sys,wave,numpy as np,json
out=pathlib.Path(sys.argv[1]);out.mkdir(parents=True,exist_ok=True)
count=int(sys.argv[2]) if len(sys.argv)>2 else 6
seconds=int(sys.argv[3]) if len(sys.argv)>3 else 16
names=['Kick','Bass','Lead Vocal','Guitar L','Backing Vocal','Synth Pad','Percussion','Keys','FX','Snare','Guitar R','Ambience']
files=[]
for k in range(count):
 sr=48000; p=out/f'{k+1:02d} {names[k%len(names)]}.wav'
 with wave.open(str(p),'wb') as w:
  w.setparams((2,3,sr,seconds*sr,'NONE','not compressed'))
  for start in range(0,seconds*sr,32768):
   n=np.arange(start,min(start+32768,seconds*sr));t=n/sr
   freq=[57,83,330,440,660,220,3200,550,1400,180,370,900][k%12]
   env=(.3+.7*np.exp(-12*np.mod(t,.5))) if k in [0,6,9] else .65+.25*np.sin(2*np.pi*.37*t)
   x=.035*env*(np.sin(2*np.pi*freq*t)+.18*np.sin(2*np.pi*freq*2*t))
   l=x*(.8 if k%2 else 1);r=x if k%2==0 else x*.75
   a=np.stack((l,r),axis=-1);a=np.round(a*8388607).astype('<i4').view('u1').reshape(-1,4)[:,:3].copy()
   w.writeframesraw(a.tobytes())
 files.append(str(p))
(out/'files.json').write_text(json.dumps(files))
print(json.dumps({'files':files,'aggregate_minutes':seconds*count/60,'bits':24,'sample_rate':48000}))
