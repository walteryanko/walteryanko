#!/usr/bin/env python3
"""Independent decoder/header/loudness validation of 18 native export cases."""
import argparse,json,subprocess,pathlib,re,hashlib
p=argparse.ArgumentParser();p.add_argument('directory');a=p.parse_args();root=pathlib.Path(a.directory);cases=json.loads((root/'exports-matrix.json').read_text());rows=[]
for c in cases:
 f=root/'exports'/c['file'];r=c['metrics'];probe=json.loads(subprocess.check_output(['ffprobe','-v','error','-show_streams','-show_format','-of','json',str(f)],text=True));s=probe['streams'][0]
 ff=subprocess.run(['ffmpeg','-v','info','-nostats','-i',str(f),'-af','ebur128=peak=true','-f','null','-'],capture_output=True,text=True,check=True)
 summary=ff.stderr.rsplit('Summary:',1)[-1];m=re.search(r'I:\s*(-?[0-9.]+) LUFS.*?LRA:\s*([0-9.]+) LU.*?Peak:\s*(-?[0-9.]+) dBFS',summary,re.S);assert m
 lufs,lra,tp=map(float,m.groups());dur=float(s['duration']);native=r['metrics'];d_lufs=abs(native['integrated_lufs']-lufs);d_tp=abs(native['true_peak_dbtp']-tp)
 assert s['channels']==2 and int(s['sample_rate'])==r['sample_rate'] and int(s['bits_per_sample'])==r['bits_per_sample']
 assert abs(dur-native['duration_seconds'])<=1/r['sample_rate'] and dur>=6 and dur<=13
 assert d_lufs<=.15 and d_tp<=.4 and native['integrated_lufs'] is not None and not r['sample_clipping']
 assert hashlib.sha256(f.read_bytes()).hexdigest()==r['file_sha256']
 rows.append({'format':r['sample_format'],'sample_rate':r['sample_rate'],'mode':r['export_mode'],'duration':dur,'codec':s['codec_name'],'native_lufs':native['integrated_lufs'],'ffmpeg_lufs':lufs,'lufs_delta':d_lufs,'true_peak_delta':d_tp,'sha256':r['file_sha256'],'status':'PASS'})
for rate in [44100,48000]:
 for fmt in ['pcm16','pcm24','float32']:
  group={r['mode']:r for r in rows if r['sample_rate']==rate and r['format']==fmt}
  assert abs(group['pre_master']['native_lufs']-group['master']['native_lufs']-6)<.01
  assert len({r['sha256'] for r in group.values()})==3
(root/'independent-validation.json').write_text(json.dumps({'status':'PASS','cases':rows,'tolerances':{'lufs':.15,'true_peak':.4,'duration_frames':1},'human_listening':'NOT LISTENED'},indent=2)+'\n')
print(f'PASS: {len(rows)} exports; FFprobe headers + FFmpeg decode/LUFS/TP; master differs from pre-master and instrumental.')
