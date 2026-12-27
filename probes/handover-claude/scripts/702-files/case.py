"""case.py <case dir> <std> <now|before> [open] : one row of the table. Case: src/ policy args"""
import json,os,re,shutil,subprocess,sys
case,std,when,*rest=sys.argv[1:]
SLIP=os.environ['SLIP']; G='--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/14'
name=os.path.basename(case); world='open' if 'open' in rest else 'closed'
out=f'$BUILD/702-scratch/cases/{name}.{std[-2:]}.{when}.{world}'
shutil.rmtree(out,ignore_errors=True); os.makedirs(out); shutil.copytree(case+'/src',out+'/own')
for f in ('compile_commands.json',):
    if os.path.exists(out+'/own/'+f): os.remove(out+'/own/'+f)
opts=json.load(open(case+'/opts'))
if '--declared' in opts: i=opts.index('--declared'); del opts[i:i+2]

pol=open(case+'/policy').read()
mains=sorted(f for f in os.listdir(out+'/own') if f.endswith('.cpp'))
json.dump([{'directory':out+'/own','file':m,'arguments':['clang++-19',G,'-std='+std,'-I'+out+'/own','-c',m]} for m in mains],open(out+'/cdb.json','w'))
def value():
    r=[]
    for cc in (['clang++-19',G],['g++-13'],['g++-14']):
        c=subprocess.run([*cc,'-std='+std,'-w','-I.',*mains,'-o','../x'],cwd=out+'/own',capture_output=True)
        r.append(str(subprocess.run(['../x'],cwd=out+'/own',capture_output=True).returncode) if c.returncode==0 else 'ERR')
    return '/'.join(r)
v0=value(); env={**os.environ,'SLIP_HARNESS':'1'}
if when=='before': env['SLIP_NO_APART']='1'
open(out+'/pol','w').write(pol)
if '--from' not in opts: opts=['--from','legacy','--to','acme']+opts
if '--judge-rounds' not in opts: opts+=['--judge-rounds','40']
if world=='closed' and '--closed-world' not in opts: opts+=['--closed-world']
P=lambda *a:subprocess.run([SLIP,*a],cwd=out,capture_output=True,text=True,env=env)
x=P('migrate','run','-j','2',*opts,'--policy','pol','--db','cdb.json','--owned','own','--readonly','own/dep','--store','st','--summary','q','--declared','decl','--relative-to',out,'--patch','p')
open(out+'/run.out','w').write(x.stdout+x.stderr)
try: s=json.load(open(out+'/q'))
except Exception: print(name,std,world,when,'NO SUMMARY',(x.stdout+x.stderr)[-300:]); sys.exit(1)
c=s.get('stayer_census',{}); pub=os.path.exists(out+'/p') and os.path.getsize(out+'/p')>0
jc=next((r['site_ladders']['judged_control'] for r in reversed(s['rounds']) if (r.get('site_ladders') or {}).get('judged_control')),{})
st=[]
for t in jc.get('stays',[]):
    u=', '.join(sorted(w['name'] for w in t['units'])); 
    if t['files']: st.append(f"FILE({t['files'][0]['reason']}: {t['files'][0]['why'][:60]}): {u}")
    else: st.append('+'.join(sorted({w['reason'] for w in t['units']}))+': '+u)
ver='-'; v1='-'
if pub:
    y=P('parse','-j','2','--plan',s['plan'],'--store','st'); m=[0,s['plan']] if y.returncode==0 else None
    if m:
        y=P('verify','--round','1','-j','2','--plan',m[1],'--overlay',s['overlay'],'--store','st','--declared','decl')
        open(out+'/verify.out','w').write(y.stdout+y.stderr)
        t=re.findall(r'^((?:outcome_)?verdict .*)$',y.stdout,re.M); ver=f"exit {y.returncode} {t or (y.stdout+y.stderr)[-200:]}"
    else: ver='parse failed '+y.stderr[-200:]
    subprocess.run(['patch','-p0','-s','-i','p'],cwd=out); v1=value()
flag='' if not pub or v0==v1 else ' *** DIFFERENT ***'
print(f"{name} | {std} {world} {when} | {s['stop_reason']} {'PUB' if pub else 'nothing'} m{c.get('movers')} | {st} | {v0} -> {v1}{flag} | {ver}",flush=True)
