# sub.py <out> <bin> <none|ro|rb|own> <what: empty|comment|class|func|other> <n units or regex> [mode] [j]: the lib/Support slice's ownership on a few units, forced header in a given class
import sys,json,os,re,subprocess
o,b,cl,wh,sel=sys.argv[1:6]; mode=sys.argv[6] if len(sys.argv)>6 else 'eng'; j=sys.argv[7] if len(sys.argv)>7 else '4'
C='$BUILD/corpus/llvm'; X='$BUILD/755-scratch'; D=f'{X}/s/{o}'; os.makedirs(D,exist_ok=True)
H={'empty':'namespace mason { }\n','comment':'// nothing\n','class':'namespace mason { struct Pre755 { int v; }; }\n','func':'namespace mason { int pre755(int); }\n','other':'namespace other755 { }\n'}
db=json.load(open(C+'$BUILD/compile_commands.json')); db=[e for e in db if '/llvm/lib/Support/' in e['file'] or '/llvm/lib/Demangle/' in e['file']]
db=db[:int(sel)] if sel.isdigit() else [e for e in db if re.search(sel,e['file'])]
h=None
if cl!='none':
  p=f'{X}/pre-{cl}-{wh}'; os.makedirs(p,exist_ok=True); h=p+'/pre755.h'; open(h,'w').write('#pragma once\n'+H[wh])
  for e in db:
    if '.cpp' in e['file']: e['command']=e['command'].replace(' -std=',' -include '+h+' -std=',1); assert h in e['command']
json.dump(db,open(D+'/cdb.json','w'))
S=C+'/src/llvm/'; a=['nice',b,'migrate','run','--closed-world','--from','llvm','--to','mason','-j',j,'--db',D+'/cdb.json']
for x in ['include/llvm/ADT','include/llvm/Config','include/llvm/Demangle','include/llvm/Support','lib/Demangle','lib/Support']: a+=['--owned',S+x]
for x in ['lib/Support/BLAKE3','lib/Support/rpmalloc']: a+=['--readonly',S+x]
a+=['--rebuilt',C+'$BUILD']
if cl!='none': a+=[{'ro':'--readonly','rb':'--rebuilt','own':'--owned'}[cl],os.path.dirname(h)]
a+=['--store',D+'/st','--summary',D+'/q','--relative-to',C+'/src','--patch',D+'/p']+{'eng':['--judged-control','--judge-rounds','40'],'lad':['--site-ladders','--judge-rounds','20'],'ord':[],'plan':['--max-rounds','1']}[mode]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
U=f'{X}/unobs-'+re.sub(r'\W+','_',sel)[:60]
un=open(U).read().split('\n') if os.path.exists(U) else []
un=[u for u in un if u]
a0=a
for k in range(8):
  a=a0+[y for u in un for y in('--unobserved',u)]
  r=subprocess.run(a,stdout=open(D+'/out','w'),stderr=open(D+'/err','w'),env=env); t=open(D+'/err').read()
  if 'closure_gap' not in t: break
  un+=re.findall(r'^  (/\S+)$',t,re.M); open(U,'w').write('\n'.join(un))
try: q=json.load(open(D+'/q')); r0=q['rounds'][-1]; s=[q['stop_reason'],'movers',q['stayer_census']['movers'],'stayers',q['stayer_census']['stayers'],'files',len(q['changed_files']),'rq',r0.get('requalify_refusals'),'blk',r0.get('block_refusals')]
except Exception as x: s=['EXIT',open(D+'/err').read()[-300:]]
print(o,cl,wh,len(db),'units',mode,*s,'patch',os.path.getsize(D+'/p') if os.path.exists(D+'/p') else 0,'rc',r.returncode,flush=True)
