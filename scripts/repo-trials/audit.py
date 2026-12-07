"""Query OSV for the exact lockfiles and a verified FFmpeg release commit."""
from datetime import datetime, timezone
import concurrent.futures
import json
from pathlib import Path
import sys
import tomllib
import urllib.request

root = Path(__file__).resolve().parents[2]
output = Path(sys.argv[1])
packages = {}
def add(scope, ecosystem, name, version):
    packages.setdefault((ecosystem, name, version), set()).add(scope)
for pkg in tomllib.loads((root/'Cargo.lock').read_text())['package']:
    if pkg.get('source','').startswith('registry+'):
        add('Cargo.lock', 'crates.io', pkg['name'], pkg['version'])
# The MP3 shim is a local patch against the upstream version, outside the registry section.
for lock,scope in [('package-lock.json','frontend'),('scripts/repo-trials/package-lock.json','experiments')]:
    for k,p in json.loads((root/lock).read_text())['packages'].items():
        if k and p.get('version'): add(scope + ('-development' if p.get('dev') else ''), 'npm',p.get('name',k.rsplit('node_modules/',1)[-1]),p['version'])
keys=sorted(packages)
def query(start):
    items=keys[start:start+55]
    request=urllib.request.Request('https://api.osv.dev/v1/querybatch',data=json.dumps({'queries':[{'version':v,'package':{'name':n,'ecosystem':e}} for e,n,v in items]}).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(request,timeout=90) as f: found=json.load(f)['results']
    assert len(items)==len(found)
    return [(k,z.get('vulns',[])) for k,z in zip(items,found)]
rows=[x for batch in concurrent.futures.ThreadPoolExecutor(3).map(query,range(0,len(keys),55)) for x in batch]
summary={'service':'https://api.osv.dev/v1/querybatch','query_date':datetime.now(timezone.utc).date().isoformat(),'versions_checked':len(rows),'findings':[{'ecosystem':k[0],'package':k[1],'version':k[2],'scope':sorted(packages[k]),'ids':[v['id'] for v in vulns]} for k,vulns in rows if vulns],'direct':[{'package':k[1],'version':k[2],'ids':[v['id'] for v in vulns]} for k,vulns in rows if k[1] in {'symphonia','ebur128','hound','midly','rustfft','lucide-react','@floating-ui/dom','fuse.js','@tonaljs/chord-detect','axe-core','@tonejs/midi','fuzzysort','rbush','uplot','wavesurfer.js','meyda','pitchy','hotkeys-js','@radix-ui/react-tooltip'}]}
if len(sys.argv)>2:
    req=urllib.request.Request('https://api.osv.dev/v1/query',data=json.dumps({'commit':sys.argv[2]}).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(req,timeout=50) as f: result=json.load(f)
    summary['ffmpeg']={'commit':sys.argv[2],'ids':[x['id'] for x in result.get('vulns',[])]}
output.write_text(json.dumps(summary,indent=2)+'\n')
print(summary['versions_checked'],'versions;',len(summary['findings']),'version(s) with published advisories.')
