# macro bodies of the owned files of the patched copy that still name llvm in code; is the macro used in the slice's sources?
import re,os
A='$BUILD/755-accept/after/'; files=[l.strip() for l in open('$BUILD/755-accept/control.lst')]
txt={f:open(A+f,errors='replace').read() for f in files if os.path.exists(A+f)}
allm={}
for f,t in txt.items():
    for m in re.finditer(r'^[ \t]*#[ \t]*define[ \t]+(\w+)((?:[^\n\\]|\\.|\\\n)*)',t,re.M):
        b=re.sub(r'"(?:\\.|[^"\\\n])*"|//[^\n]*|/\*.*?\*/','',m[2],flags=re.S)
        if re.search(r'\bllvm\s*::|namespace\s+llvm\b',b): allm.setdefault(m[1],[]).append((f,t[:m.start()].count('\n')+1))
for n,w in sorted(allm.items()):
    u=[f for f,t in txt.items() if re.search(r'^(?![ \t]*#[ \t]*(?:define|undef|ifdef|ifndef|if)\b).*\b'+n+r'\b',re.sub(r'\\\n','  ',t),re.M)]
    print(n,[(f.split('include/')[-1],l) for f,l in w],'named outside directives in',len(u),[x.split('/')[-1] for x in u][:4])
print(len(allm))
