# value of the plain rename legacy->acme of each twin: shows that the twin is a wrong one if moved
import re,subprocess,os,sys
s=open('h1.py').read()
ns={'__name__':'x'}
sys.argv=['h1.py','tvx','a=/bin/true','eng','c++17','^$']
src=s[:s.index('\nOUT=')] if '\nOUT=' in s else None
if src is None:
  i=s.index('def val('); src=s[:i]
exec(src,ns)
for f in ('twins','twins2','twins3'):
  if f in ns: ns[f]()
P=ns['P']; import collections; out=collections.Counter()
for k,(F,h,_) in sorted(P.items()):
  if not re.search(sys.argv[5] if 0 else r'^(t3-(aux|own|inl)|t2|tw)-.*/macro/include$',k): continue
  for n,t in F.items():
    p='tv/'+n; os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t if n==h else t.replace('legacy','acme'))
  r=[]
  for c in ('clang++-19','g++-13'):
    x=subprocess.run([c,'-w','-std=c++17','tv/m.cpp','-o','tv/x'],capture_output=True)
    r.append('noc' if x.returncode else str(subprocess.run(['tv/x']).returncode))
  print(k.split('/')[0],'/'.join(r))
