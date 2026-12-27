# cen.py <bin> <sup|ir>: one plan (ordinary, one round) of the slice's units; T737LOG lists every row whose routes are missing
import sys,json,os,re,subprocess
b,which=sys.argv[1:3]; C='$BUILD/corpus/llvm'; D=f'$BUILD/737-scratch/cen-{which}'; os.makedirs(D,exist_ok=True); S=C+'/src/llvm/'
db=json.load(open(C+'$BUILD/compile_commands.json'))
sel={'sup':('/llvm/lib/Support/','/llvm/lib/Demangle/'),'ir':('/llvm/lib/IR/',),'sup2':('/llvm/lib/Support/','/llvm/lib/Demangle/'),'clo':('/llvm/lib/Support/','/llvm/lib/Demangle/','/llvm/lib/IR/','/llvm/lib/BinaryFormat/','/llvm/lib/Bitstream/','/llvm/lib/Remarks/','/llvm/lib/TableGen/','/llvm/lib/TargetParser/','/llvm/lib/Testing/Support/','/llvm/utils/TableGen/Basic/','/llvm/unittests/Support/','/third-party/unittest/')}[which]
db=[e for e in db if any(x in e['file'] for x in sel) and (which=='clo' and not re.search('CommandLineInit|DynamicLibrary/',e['file']) or '/unittests/' not in e['file'])]
json.dump(db,open(D+'/cdb.json','w'))
a=['nice',b,'migrate','run','--closed-world','--from','llvm','--to','mason','-j',sys.argv[3] if len(sys.argv)>3 else '16','--db',D+'/cdb.json','--max-rounds','1']
if which=='sup':
  own=['include/llvm/ADT','include/llvm/Config','include/llvm/Demangle','include/llvm/Support','lib/Demangle','lib/Support']; ro=['lib/Support/BLAKE3','lib/Support/rpmalloc']
elif which=='sup2': own=['lib/Support','include/llvm/Support']; ro=['include/llvm/ADT','include/llvm/Config','include/llvm/Demangle','lib/Demangle','lib/Support/BLAKE3','lib/Support/rpmalloc']
elif which=='clo':
  t=open('$BUILD/wt/737/bench/targets.toml').read().split('\n[support]')[1]; g=lambda k: [C+'/'+x for x in re.findall(r'"(.*?)"',re.search(r'\n'+k+r' = \[(.*?)\n\]',t,re.S).group(1))]
  own=g('owned'); ro=g('readonly')
else: own=['include/llvm/IR','lib/IR']; ro=[]
a+=sum((['--owned',x if x[0]=='/' else S+x] for x in own),[]); a+=sum((['--readonly',x if x[0]=='/' else S+x] for x in ro),[])
a+=['--rebuilt',C+'$BUILD','--store',D+'/st','--summary',D+'/q','--relative-to',C+'/src','--patch',D+'/p']
if len(sys.argv)>4: a+=sys.argv[4].split()
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env.update(SLIP_HARNESS='1',T737LOG=D+'/log',T737BODY='1')
if os.path.exists(D+'/log'): os.remove(D+'/log')
un=[]
for k in range(8):
  r=subprocess.run(a+[y for u in un for y in('--unobserved',u)],stdout=open(D+'/out','w'),stderr=open(D+'/err','w'),env=env); t=open(D+'/err').read()
  if 'closure_gap' not in t: break
  un+=re.findall(r'^  (/\S+)$',t,re.M)
print(which,len(db),'units rc',r.returncode,len(un),'unobserved',t[-300:])
