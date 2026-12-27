"""img.py <slip> <workers> <label>: verify WP-609's published image (pre against that image) of every right program lost by the stop, as an image of its own."""
import json,os,pathlib,shutil,subprocess,sys,collections,re
from concurrent.futures import ThreadPoolExecutor
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
def sh(c,w): return subprocess.run(['nice','-n','10','timeout','200',*map(str,c)],cwd=w,capture_output=True,text=True,env=ENV,errors='replace')
L=lambda f:{(r['name'],r['std']):r for r in map(json.loads,open(f))}
o,n=L('$BUILD/609-scratch/hard-hrord.jsonl'),L('$BUILD/617-scratch/hard-u5ord.jsonl')
K=[k for k in o if k[0].endswith('right') and o[k]['st']=='same' and n[k]['st']!='same']
H=pathlib.Path('$BUILD/609-scratch/hard/hrord')
def one(k):
    d=H/(''.join(c if c.isalnum() else '_' for c in k[0]+k[1])+'ord'); w=pathlib.Path('$BUILD/617-scratch/img')/LABEL/d.name; shutil.rmtree(w,ignore_errors=True); w.mkdir(parents=True)
    shutil.copytree(d/'src',w/'post'); subprocess.run(['patch','-p0','-s','-d',w/'post'],input=(d/'p').read_text(),text=True,check=True)
    shutil.copytree(d/'dep',w/'dep'); r=dict(name=k[0],std=k[1]); pt=(d/'p').read_text(); r['stays']='namespace legacy {' in '\n'.join(l for l in pt.splitlines() if l[:1]=='+') or not pt
    # the text of the template h is in the patch unchanged?
    q=sh([SLIP,'plan','--db',d/'cdb.json','--store',w/'st','-j','1'],w); pid=re.search(r'[0-9a-f]{16,}',q.stdout+q.stderr)
    if not pid: r['err']=(q.stdout+q.stderr)[-300:]; return r
    pid=pid.group(0); q=sh([SLIP,'parse','--plan',pid,'--owned',d/'src','--store',w/'st','-j','1'],w)
    if q.returncode: r['err']='parse '+(q.stdout+q.stderr)[-300:]; return r
    q=sh([SLIP,'verify','--plan',pid,'--declared',d/'d.decl','--root',d/'src','--post',w/'post','--store',w/'st','-j','1','--findings','50','--report',w/'r.json'],w)
    r['rc']=q.returncode; r['out']=(q.stdout+q.stderr)[-2500:]; shutil.rmtree(w/'st',ignore_errors=True); return r
if __name__=='__main__':
    SLIP,N,LABEL=sys.argv[1:4]; k=[x for x in K if x[0].split('|')[0] in ('other_file','other_file_dep','extern_template','declared_only','two_types')] if len(sys.argv)>4 else K; print(len(K),len(k))
    with ThreadPoolExecutor(int(N)) as e, open(f'$BUILD/617-scratch/img-{LABEL}.jsonl','w') as f:
        for r in e.map(one,k): f.write(json.dumps(r)+'\n'); f.flush()
    print('DONE')
