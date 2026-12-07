"""Prepare an official small CPython runtime. No third-party Python packages."""
from pathlib import Path
import urllib.request,hashlib,zipfile,json,io
root=Path(__file__).resolve().parents[1]
url='https://www.python.org/ftp/python/3.12.10/python-3.12.10-embed-amd64.zip'
data=urllib.request.urlopen(url,timeout=60).read()
if hashlib.md5(data).hexdigest()!='fe8ef205f2e9c3ba44d0cf9954e1abd3':raise RuntimeError('Official runtime checksum differs')
dest=root/'runtime/python';dest.mkdir(parents=True,exist_ok=True)
with zipfile.ZipFile(io.BytesIO(data)) as z:z.extractall(dest)
# -I and a fixed bundled worker; no pip, user packages or arbitrary scripts.
(dest/'python312._pth').write_text('python312.zip\n.\n',encoding='ascii')
(root/'runtime/PYTHON-MANIFEST.json').write_text(json.dumps({'url':url,'sha256':hashlib.sha256(data).hexdigest(),'upstream_md5':hashlib.md5(data).hexdigest(),'purpose':'Frozen symbolic composer only; no networking or training','license':'PSF; see runtime/python/LICENSE.txt'},indent=2)+'\n')
print('Official CPython runtime prepared:',len(data),'bytes')
