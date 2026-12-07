"""Provision the existing pinned 84 MB MIT model during build, never on first launch."""
from pathlib import Path
import hashlib,json,os,urllib.request
root=Path(__file__).resolve().parents[1]
url='https://huggingface.co/datasets/Retrobear/demucs.cpp/resolve/main/ggml-model-htdemucs-4s-f16.bin?download=true'
expected='72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064'
path=root/'models/ggml-model-htdemucs-4s-f16.bin'
path.parent.mkdir(exist_ok=True)
def digest(p):
    h=hashlib.sha256()
    with p.open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):h.update(chunk)
    return h.hexdigest()
if not path.exists() or digest(path)!=expected:
    partial=path.with_suffix('.download')
    try:
        with urllib.request.urlopen(url,timeout=120) as source,partial.open('wb') as target:
            while chunk:=source.read(1024*1024):target.write(chunk)
            target.flush();os.fsync(target.fileno())
        if digest(partial)!=expected:raise RuntimeError('Pinned model SHA256 mismatch')
        partial.replace(path)
    finally:partial.unlink(missing_ok=True)
(path.parent/'MODEL-MANIFEST.json').write_text(json.dumps({'url':url,'sha256':expected,'bytes':path.stat().st_size,'model':'HTDemucs 4s f16','license':'MIT','personal_data':False},indent=2)+'\n')
print('Verified separation model:',path.stat().st_size,'bytes;',expected)
