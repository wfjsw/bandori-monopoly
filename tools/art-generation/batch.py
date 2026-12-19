#!/usr/bin/env python3
"""Small dependency-free OpenAI-compatible image Batch/flex pipeline.

Uses only a configured endpoint/key, never a credentials file committed to Git.
"""
from __future__ import annotations
import argparse, concurrent.futures, json, mimetypes, os, pathlib, time, urllib.error, urllib.request, uuid

ROOT = pathlib.Path(__file__).resolve().parents[2]
DEFAULT_SPEC = ROOT / 'art-source/prompts/first-batch.json'
STATE = ROOT / 'art-source/batch-state.json'

def settings():
    return (os.environ.get('ART_OPENAI_BASE_URL', 'http://127.0.0.1:3425/v1').rstrip('/'),
            os.environ.get('ART_OPENAI_API_KEY', ''))

def request(path, body=None, method='POST', form=None, timeout=180):
    base, key = settings()
    headers = {'Authorization': 'Bearer ' + key, 'User-Agent': 'curl/8.14.1'}
    data = None
    if form:
        boundary = '----art-' + uuid.uuid4().hex
        chunks = []
        for name, value in form.items():

            filename = 'batch.jsonl' if name == 'file' else ''
            filepart = f'; filename="{filename}"' if filename else ''
            content_type = 'Content-Type: application/json\r\n' if filename else ''
            chunks += [f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"{filepart}\r\n{content_type}\r\n{value}\r\n'.encode()]
        data = b''.join(chunks) + f'--{boundary}--\r\n'.encode()
        headers['Content-Type'] = 'multipart/form-data; boundary=' + boundary
    elif body is not None:
        data = json.dumps(body).encode()
        headers['Content-Type'] = 'application/json'
    req = urllib.request.Request(base + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            raw = r.read()
    except urllib.error.HTTPError as e:
        raw = e.read()
        if not raw: raise RuntimeError(f'{e.code} {path}') from e
        raise RuntimeError(f'{e.code} {path}: {raw.decode()}') from e
    return json.loads(raw) if raw else {}

def specs(path): return json.loads(path.read_text())
def body(spec): return {k:v for k,v in spec.items() if k not in {'id','references'}} | {'service_tier':'flex'}

def submit(spec_path):
    lines = '\n'.join(json.dumps({'custom_id':s['id'], 'method':'POST', 'url':'/v1/images/generations', 'body':body(s)}) for s in specs(spec_path)) + '\n'
    f = request('/files', form={'purpose':'batch','file':lines})
    b = request('/batches', {'input_file_id':f['id'],'endpoint':'/v1/images/generations','completion_window':'24h'})
    STATE.write_text(json.dumps({'file':f,'batch':b,'spec':str(spec_path)},indent=2))
    print(json.dumps(b,indent=2))

def collect():
    state = json.loads(STATE.read_text())
    b = request('/batches/' + state['batch']['id'], method='GET')
    state['batch'] = b; STATE.write_text(json.dumps(state,indent=2))
    print(json.dumps({k:b.get(k) for k in ['id','status','request_counts','output_file_id','error_file_id']},indent=2))
    return b

def download():
    state = json.loads(STATE.read_text()); b = state['batch']
    if not b.get('output_file_id'): raise RuntimeError('Batch not complete: ' + b['status'])
    base, key = settings()
    with urllib.request.urlopen(urllib.request.Request(base + '/files/' + b['output_file_id'] + '/content',headers={'Authorization':'Bearer '+key}), timeout=180) as r: lines = r.read().decode().splitlines()
    import base64
    for line in lines:
        row = json.loads(line); data = row['response']['body']['data'][0]
        out = ROOT / 'art-source/masters' / (row['custom_id'] + '.png')
        out.write_bytes(base64.b64decode(data['b64_json'])); print(out)

def flex(spec_path, jobs):
    import base64
    def one(s):
        d = request('/images/generations', body(s), timeout=300)
        out = ROOT / 'art-source/masters' / (s['id'] + '.png')
        out.write_bytes(base64.b64decode(d['data'][0]['b64_json']))
        return {'id':s['id'],'path':str(out),'usage':d.get('usage')}
    with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
        for result in pool.map(one,specs(spec_path)): print(json.dumps(result),flush=True)

if __name__ == '__main__':
    p = argparse.ArgumentParser(); p.add_argument('action',choices=['submit','collect','download','flex']); p.add_argument('--spec',type=pathlib.Path,default=DEFAULT_SPEC); p.add_argument('--jobs',type=int,default=2); a=p.parse_args()
    {'submit':lambda:submit(a.spec),'collect':collect,'download':download,'flex':lambda:flex(a.spec,a.jobs)}[a.action]()
