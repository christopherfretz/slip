# which units of the slice compile at gnu++23 with libstdc++ 13, plain compiler: syn.sh <g|clang>
python3 - $1 <<'P'
import json,re,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
w=sys.argv[1]; d=[e for e in json.load(open(f'$BUILD/corpus13{w}/llvm$BUILD/compile_commands.json')) if re.search(r'/llvm/lib/(Support|Demangle)/',e['file'])]
def f(e):
    c=re.sub(r' -o \S+',' -fsyntax-only',e['command']); r=subprocess.run(['nice','-n','10','sh','-c',c],cwd=e['directory'] if __import__('os').path.isdir(e['directory']) else '$BUILD',capture_output=True,text=True)
    m=re.search(r'.*error:.*',r.stderr); return e['file'].split('/src/')[-1],r.returncode,m and m[0]
with ThreadPoolExecutor(4) as x: R=list(x.map(f,d))
print(w,len(R),'compile',sum(r[1]==0 for r in R)); [print('  ',r) for r in R if r[1]]
P
