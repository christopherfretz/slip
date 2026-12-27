#!/usr/bin/python3 -IS
# Stand-in for the slip binary that the tests start: runs $SLIP_REAL and logs what each run ended with
import os,sys,subprocess,json,hashlib,re
real=os.environ['SLIP_REAL']; log=os.environ['SLIP_LOG']; a=sys.argv[1:]
r=subprocess.run([real,*a]).returncode
def opt(n): return a[a.index(n)+1] if n in a and a.index(n)+1<len(a) else None
try:
    if a[:2]==['migrate','run']:
        s=json.load(open(opt('--summary'))) if opt('--summary') else {}
        p=opt('--patch'); t=open(p,'rb').read() if p and os.path.exists(p) else b''
        d=os.path.dirname(opt('--summary') or opt('--store') or '')
        scrub=lambda b:re.sub(rb'/[^ \t\n]*?/(?=[^/ \t\n]+)',b'',b)
        mode='engine' if '--judged-control' in a else 'ladders' if '--site-ladders' in a else 'ordinary'
        std=re.findall(r'-std=[a-z+0-9]+',open(opt('--db')).read()) if opt('--db') else []
        json.dump({'mode':mode,'dir':d,'sum':opt('--summary'),'args':a,'std':sorted(set(std)),'rc':r,'n':s.get('judge_rounds'),'moved':len(s.get('changed_files') or []),'stop':s.get('stop_reason'),'patch':hashlib.sha1(b'\n'.join(l for l in t.split(b'\n') if l[:1] in b'+-' and l[:3] not in(b'+++',b'---'))).hexdigest()[:10] if t else None},open(f'{log}/{os.getpid()}-{os.urandom(3).hex()}','w'))
except Exception as e: open(f'{log}/err-{os.getpid()}','w').write(repr(e)+repr(a))
sys.exit(r if r>=0 else 128-r)
