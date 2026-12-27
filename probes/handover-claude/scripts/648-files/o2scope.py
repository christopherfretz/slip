"""o2scope.py: image-building tests from log/*.jsonl; which have a program that compares addresses, has C linkage or a block-scope declaration (regex over the kept sources)."""
import json,os,re,collections,glob,sys
T=collections.defaultdict(set); seen={}
R={'clink':r'extern\s*"C"','addr':r'[=!]=\s*&\s*\w|&\s*[\w:]+(\s*<[^<>]*>)?\s*[=!]=[^=]','block':None}
def block(t):
    t=re.sub(r'//.*|/\*.*?\*/|"(\\.|[^"\\])*"','',t); out=False; st=[]; last=0
    for m in re.finditer(r'[{};]',t):
        seg=t[last:m.start()].strip(); last=m.end(); c=m[0]
        if c=='{': st.append('f' if (re.search(r'\)\s*(const|noexcept|->.*|mutable|:.*)?\s*$',seg,re.S) and not re.search(r'\b(namespace|class|struct|enum|union)\b[^()]*$',seg)) or (st and st[-1]=='f' and not re.search(r'\b(class|struct|union|enum|namespace)\b',seg)) else 'n')
        elif c=='}':
            if st: st.pop()
        elif st and st[-1]=='f' and (re.match(r'extern\b',seg) or (re.match(r'(?!return|throw|delete|using|co_|typedef|goto|new\b|if|for|while|else|case)(const\s+)?[\w:]+(\s*<[^;=]*>)?[\s*&]+\w+\s*\((|void|[\w:]+[\s*&]*(\s*\w+)?(,\s*[\w:]+[\s*&]*(\s*\w+)?)*)\)(\s*noexcept)?$',seg) and not re.search(r'\(\s*\d',seg))): return True
    return False
for c in glob.glob('$BUILD/648-scratch/keep/*/cmd'):
    j=json.load(open(c)); d=os.path.dirname(c); key=(j['loc'],j['test']); T[key].add('any')
    for f in os.listdir(d):
        if f=='cmd' or f.endswith('.o') : continue
        t=open(d+'/'+f,errors='replace').read()
        for k,rx in R.items():
            if (block(t) if rx is None else re.search(rx,t)): T[key].add(k)
B=collections.defaultdict(collections.Counter)
for (loc,t),s in T.items():
    b=re.sub(r'.*/tests/','',loc).split('/')[0].split(':')[0]
    for k in s: B[b][k]+=1
    if s-{'any'}: B[b]['narrow']+=1
for b,c in sorted(B.items()): print(b,dict(c))
json.dump(sorted({t for (l,t),s in T.items() if s-{'any'}}),open('$BUILD/648-scratch/narrow.json','w'))
