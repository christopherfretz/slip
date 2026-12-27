"""SLIP=<bin> run1.py <outdir> <std> <mode> <dir with own/ dep/ or flat> [policy line...]"""
import json,os,re,shutil,subprocess,sys
SLIP=os.environ['SLIP']; out,std,mode,src,*pol=sys.argv[1:]
G='--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/14'
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','10'],'ordinary':[]}
FROM=os.environ.get('FROM','legacy'); TO=os.environ.get('TO','acme')
shutil.rmtree(out,ignore_errors=True)
if os.path.isdir(src+'/own'): shutil.copytree(src,out)
else: os.makedirs(out); shutil.copytree(src,out+'/own'); 
os.makedirs(out+'/dep',exist_ok=True)
out=os.path.abspath(out)
mains=sorted(f for f in os.listdir(out+'/own') if f.endswith('.cpp'))
json.dump([{'directory':out,'file':'own/'+m,'arguments':['clang++-19',G,'-std='+std,'-Idep','-Iown','-c','own/'+m]} for m in mains],open(out+'/cdb.json','w'))
def value():
    r=[]
    for cc in (['g++-13'],['g++-14'],['clang++-19',G]):
        c=subprocess.run([*cc,'-std='+std,'-Idep','-Iown',*['own/'+m for m in mains],'-o','x'],cwd=out,capture_output=True)
        r.append(str(subprocess.run(['./x'],cwd=out).returncode) if c.returncode==0 else 'ERR')
    return '/'.join(r)
v0=value() if not os.environ.get('NOVAL') else '-'
a=[SLIP,'migrate','run','--closed-world','--db','cdb.json','--from',FROM,'--to',TO,'--owned','own','--readonly','dep','--store','st','-j','2','--patch','p','--summary','q','--declared','decl','--relative-to',out,*M[mode]]
if pol: open(out+'/pol','w').write('\n'.join(pol)+'\n'); a+=['--policy','pol']
x=subprocess.run(a,cwd=out,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
open(out+'/run.out','w').write(x.stdout+x.stderr)
try: s=json.load(open(out+'/q'))
except Exception: print('NO SUMMARY',x.returncode,(x.stdout+x.stderr)[-600:]); sys.exit(1)
c=s.get('stayer_census',{})
pub=os.path.exists(out+'/p') and os.path.getsize(out+'/p')>0
if pub: subprocess.run(['patch','-p0','-s','-i','p'],cwd=out)
print(f"{os.path.basename(src)} {std} {mode} {s['stop_reason']} {'PUBLISHED' if pub else 'nothing'} movers {c.get('movers')} stayers {c.get('stayers')} value {v0} -> {value() if pub and v0!='-' else '-'}")
if os.environ.get('V'):
    jc=next((r['site_ladders']['judged_control'] for r in reversed(s['rounds']) if (r.get('site_ladders') or {}).get('judged_control')),{})
    def rows(u,ind):
        for r in u.get('readers',[]):
            print(ind,'reader',os.path.basename(r['main'] or '?'))
            for w in r['rows']:
                e=w['evidence']
                if isinstance(e,dict) and 'kind' in e:
                    f=lambda m: '-' if not m else f"{os.path.basename(m['path'])}:{m['line']}:{m['column']}@{m['offset']} {m['node']} [{m['what'][:260]}]"
                    print(ind,' ',w['reason'],e['kind'],'key',(e['key'] or '')[:10],'PRE',f(e['pre']),'POST',f(e['post']),'sites',[(os.path.basename(t['path']),t['lo'],t['hi']) for t in w['sites']])
                elif isinstance(e,dict): print(ind,' ',w['reason'],e.get('message'),[(t['kind'],os.path.basename(t['path']),t['lo'],t['hi']) for t in e.get('sites',[])],'sites',[(os.path.basename(t['path']),t['lo'],t['hi']) for t in w['sites']])
                else: print(ind,' ',w['reason'],e)
        for i in u.get('issues',[]): print(ind,'issue',json.dumps(i)[:300])
    for st in jc.get('stays',[]):
        print(' stay: judgments',st['judgments'],'units',[(u['name'],u['reason']) for u in st['units']],'files',[(os.path.basename(f['main'] or '?'),f['reason'],f['why'][:200],f['held']) for f in st['files']])
        rows(st['unpublished'],'   ')
    print(' last: stop',jc.get('stop'),'judgments',jc.get('judgments'),'refused_stay',json.dumps(jc.get('refused_stay'))[:400])
    rows(jc.get('unpublished',{}),'   ')
