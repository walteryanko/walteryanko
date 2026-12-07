#!/usr/bin/env python3
"""Independent FFmpeg decode + numerical comparison. Human listening stays NOT LISTENED.
Usage: compare-separation.py INPUT BASELINE_DIR CANDIDATE_DIR REPORT_JSON
Requires numpy and ffmpeg for QA only. Never part of the shipped runtime.
"""
import hashlib,json,pathlib,subprocess,sys
import numpy as np
source,baseline,candidate,report=map(pathlib.Path,sys.argv[1:])
def decode(p):
    return np.frombuffer(subprocess.check_output(['ffmpeg','-v','error','-i',str(p),'-f','f32le','-ar','44100','-ac','2','-']),dtype='<f4').reshape(-1,2)
def db(x): return float(20*np.log10(max(float(x),1e-20)))
original=decode(source);combined=np.zeros_like(original,dtype=np.float64);rows=[]
for name in ['Drums','Bass','Other','Lead Vocal']:
    a,b=decode(baseline/(name+'.wav')),decode(candidate/(name+'.wav'))
    assert len(a)==len(b)==len(original), 'Unexpected length / alignment contract violation'
    assert np.isfinite(b).all(),'Nonfinite neural output'
    error=np.mean((a.astype(np.float64)-b)**2);energy=np.mean(a.astype(np.float64)**2)
    combined+=b
    rows.append({'stem':name,'frames':len(b),'sample_rate':44100,'channels':2,
      'peak_dbfs':db(np.max(np.abs(b))),'rms_dbfs':db(np.sqrt(np.mean(b.astype(np.float64)**2))),
      'dc':list(map(float,b.mean(axis=0,dtype=np.float64))),
      'max_sample_delta_from_baseline':float(np.max(np.abs(a-b))),
      'relative_error_db':float(10*np.log10(max(error/max(energy,1e-20),1e-30))),
      'sample_clipping_count':int(np.count_nonzero(np.abs(b)>=1)),
      'sha256':hashlib.sha256((candidate/(name+'.wav')).read_bytes()).hexdigest()})
residual=original-combined
result={'input_sha256':hashlib.sha256(source.read_bytes()).hexdigest(),'stems':rows,
 'residual_rms_dbfs':db(np.sqrt(np.mean(residual**2))),
 'human_listening':'NOT LISTENED','interpretation':'Numerical integrity and change evidence only. Residual and error are not perceptual approval or a real-music SDR score.'}
report.write_text(json.dumps(result,indent=2))
print(json.dumps(result,indent=2))
