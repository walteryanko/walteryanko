#!/usr/bin/env python3
"""Independent FFmpeg cross-check using generated, copyright-free float PCM."""
import argparse,array,hashlib,json,math,pathlib,re,struct,subprocess,tempfile
p=argparse.ArgumentParser();p.add_argument('--meter',default='target/release/examples/measure_loudness');p.add_argument('--ffmpeg',default='ffmpeg');p.add_argument('--out');a=p.parse_args()
def wav(path,sr,segments,frequency=1000,phase=0,fade_seconds=0):
 samples=array.array('f')
 for seconds,db in segments:
  amp=10**(db/20)
  for i in range(round(sr*seconds)):
   s=amp*math.sin(2*math.pi*frequency*i/sr+phase);samples.extend((s,s))
 if fade_seconds:
  frames=len(samples)//2; fade=round(sr*fade_seconds)
  for i in range(min(fade,frames//2)):
   # Smooth cosine fade removes a broadband step while preserving the known periodic peak.
   g=0.5*(1-math.cos(math.pi*i/fade))
   for c in range(2): samples[i*2+c]*=g;samples[(frames-1-i)*2+c]*=g
 body=samples.tobytes()
 path.write_bytes(b'RIFF'+struct.pack('<I',36+len(body))+b'WAVEfmt '+struct.pack('<IHHIIHH',16,3,2,sr,sr*8,8,32)+b'data'+struct.pack('<I',len(body))+body)
checks=[]
with tempfile.TemporaryDirectory(prefix='stempilot-loudness-') as tmp:
 for name,sr,segments,freq,phase in [('alignment-48k',48000,[(4,-18)],1000,0),('alignment-44k1',44100,[(4,-18)],1000,0),('intersample-48k',48000,[(1,-1)],12000,math.pi/4),('relative-gating',48000,[(30,-18),(30,-48)],1000,0),('lra-10lu',48000,[(30,-28),(30,-18)],1000,0)]:
  f=pathlib.Path(tmp)/(name+'.wav');wav(f,sr,segments,freq,phase,0.02 if name=='intersample-48k' else 0)
  native=json.loads(subprocess.check_output([str(pathlib.Path(a.meter).resolve()),str(f)],text=True))
  r=subprocess.run([a.ffmpeg,'-hide_banner','-nostats','-i',str(f),'-af','ebur128=peak=true','-f','null','-'],capture_output=True,text=True,check=True)
  summary=r.stderr.rsplit('Summary:',1)[-1]
  match=re.search(r'I:\s*(-?[0-9.]+) LUFS.*?LRA:\s*([0-9.]+) LU.*?Peak:\s*(-?[0-9.]+) dBFS',summary,re.S)
  if not match: raise RuntimeError('Could not parse independent FFmpeg measurements: '+summary)
  independent=dict(zip(['integrated_lufs','lra_lu','true_peak_dbtp'],map(float,match.groups())))
  windows=re.findall(r'\bt:\s*[0-9.]+\s+TARGET:.*?\bM:\s*(-?[0-9.]+)\s+S:\s*(-?[0-9.]+)',r.stderr)
  if not windows: raise RuntimeError('FFmpeg momentary/short-term windows unavailable')
  independent.update(dict(zip(['momentary_lufs','short_term_lufs'],map(float,windows[-1]))))
  delta={k:native[k]-v for k,v in independent.items() if native[k] is not None}
  limits={'integrated_lufs':0.15,'lra_lu':0.3,'true_peak_dbtp':0.4,'momentary_lufs':0.15,'short_term_lufs':0.15}
  passed=all(abs(delta[k])<=limits[k] for k in delta)
  checks.append({'fixture':name,'sample_rate':sr,'pcm_file_sha256':hashlib.sha256(f.read_bytes()).hexdigest(),'native':{k:native[k] for k in independent},'unavailable_metrics':[k for k in independent if native[k] is None],'ffmpeg':independent,'delta':delta,'tolerance':limits,'passed':passed})
report={'status':'passed' if all(c['passed'] for c in checks) else 'failed','reference':'FFmpeg ebur128 filter, synthetic float32 WAV, no external music','ffmpeg_version':subprocess.check_output([a.ffmpeg,'-version'],text=True).splitlines()[0],'checks':checks,'limitations':'Synthetic numerical comparison; no certification or listening/Windows acceptance claim.'}
text=json.dumps(report,indent=2)
if a.out:pathlib.Path(a.out).write_text(text+'\n')
print(text)
raise SystemExit(0 if report['status']=='passed' else 1)
