# usage: verify_forms.py <slip> <probe outdir>: per published image the rows of verify, and whether the two digests differ
import json,subprocess,os,shutil
from concurrent.futures import ThreadPoolExecutor
import sys
S=sys.argv[1]; P=sys.argv[2]; env=dict(os.environ,SLIP_HARNESS='1')
def one(c):
    d=P+'/'+c; j=json.load(open(d+'/summary.json'))
    st=d+'/vstore'; shutil.rmtree(st,ignore_errors=True); src=d+'/src'
    r=subprocess.run([S,'parse','-j','1','--db',src+'/compile_commands.json','--store',st,'--owned',src,'--readonly',src+'/dep'],capture_output=True,text=True,env=env)
    plan=[l[5:].strip() for l in r.stdout.splitlines() if l.startswith('plan ')][0]
    shutil.copytree(d+'/store/blobs',st+'/blobs',dirs_exist_ok=True)
    for x in os.listdir(d+'/store'):
        if 'overlay' in x: shutil.copytree(d+'/store/'+x,st+'/'+x,dirs_exist_ok=True)
    r=subprocess.run([S,'verify','--round','1','--findings','1000','-j','1','--plan',plan,'--overlay',j['overlay'],'--store',st,'--declared',d+'/d.decl','--report',d+'/report.json'],capture_output=True,text=True,env=env)
    q=json.load(open(d+'/report.json')); o=q['observers']
    rows=[(g['kind'],g['name'],g.get('cause'),'DIFFER' if g['pre']!=g['post'] else 'equal') for g in q['findings']['groups']]
    return f"{c:24} rc {r.returncode} not_parsed={o['not_parsed']} unverifiable={o['unverifiable']} failed={o['failed']} rows={rows}"
cs=sorted(x for x in os.listdir(P) if os.path.exists(P+'/'+x+'/summary.json'))
with ThreadPoolExecutor(4) as e:
    for l in e.map(one,cs): print(l,flush=True)
