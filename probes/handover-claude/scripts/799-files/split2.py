# split.py <rows file> [image prefix]: per judged image, the readers that the comparison released, split by whether their rows lie in emitted code
# A row's holder is found by the unqualified name of its entity (row name) among the image's emitted symbols, demangled.
# emitted: a symbol of that very qualified name (template arguments and parameters left out). not emitted: a name, but no symbol of it.
# differs: not equal on both sides, or on one side only; the lines per reader count these alone
# no holder: the row has no name to look for. Both of the last two count as NOT emitted; the third is also its own number.
import sys,json,subprocess,collections,re
def demangle(names):
    n=[x.split('.')[0] if x.startswith('_Z') else x for x in names]
    return subprocess.run(['c++filt'],input='\n'.join(n),capture_output=True,text=True).stdout.split('\n')[:len(n)]
def plain(s):
    # drop [clone ..], template arguments, parameters, a return type
    s=re.sub(r' \[.*','',s); out='';d=0;i=0
    s=re.sub(r'operator(<<=|>>=|<=>|<<|>>|<=|>=|->\*|->|<|>|\(\))',lambda m:'operator'+''.join({'<':'\x01','>':'\x02','(':'\x03',')':'\x04'}.get(c,c) for c in m[1]),s)
    s=s.replace('(anonymous namespace)','{anon}')
    for c in s:
        if c in '<(':
            if c=='(' and d==0: break
            d+=1
        elif c in '>)': d-=1
        elif d==0: out+=c
    return out.strip().split(' ')[-1]
t=collections.OrderedDict()
for l in open(sys.argv[1]):
    r=json.loads(l); k=(r['image'],r['round']); e=t.setdefault(k,{'c':None,'r':[],'h':[],'n':[]})
    if 'split' in r: print(r['image'][:12],{k:r[k] for k in('readers','records_alone','comparison','records_with_undecided','refused')}); continue
    if 'ms' in r: e['c']=r
    elif 'not_asked' in r: e['n'].append(r)
    elif 'held' in r: e['h'].append(r)
    else: e['r'].append(r)
for (im,rd),e in t.items():
    c=e['c'] or {}; both=[0,0]; rows=collections.Counter(); kinds=collections.Counter(); bad=collections.Counter(); strict=[0,0]; per=[]
    for r in e['r']:
        have={plain(x) for x in demangle(r['emitted'])}; have.discard('')
        need=False; dif=collections.Counter(); what=collections.Counter()
        for f in r['rows']:
            n=plain(f['name'] or ''); w='no holder' if not n else 'emitted' if n in have else 'not emitted'
            rows[w]+=1; kinds[(f['kind'],'equal' if f['equal'] else 'differs')]+=1; need|=w!='emitted'
            if not f['equal']:
                dif[w]+=1
                if w!='emitted': what[(f['kind'],(f['name'] or '-')[:70])]+=1
            if w!='emitted': bad[(w,f['name'][:80],f['file'].split('/')[-1])]+=1
        both[need]+=1; strict[any(dif[w] for w in ('not emitted','no holder'))]+=1
        per.append(f"       {r['reader'].split('/')[-1]}: differing rows {dict(dif)}"+(' '+str(what.most_common(3)) if '-v' in sys.argv else ''))
    print(f"image {im[:12]} round {rd}: compared {c.get('asked')} ({c.get('ms')} ms); released {len(e['r'])} = {both[0]} emitted rows only + {both[1]} also not-emitted rows; rows {dict(rows)}; {dict(kinds)}")
    print(f"    by DIFFERING rows only: {strict[0]} readers have them in emitted code alone, {strict[1]} also (or only) where nothing is emitted")
    print('\n'.join(per))
    if e['n']: print('    verify refuses, not asked:',[(r['reader'].split('/')[-1],r['not_asked'][:120]) for r in e['n']][:14])
    same=[r for r in e['h'] if r['held'].startswith('it reads no file')]
    if e['h']: print(f"    held by the comparison {len(e['h'])}, of them {len(same)} that read no changed file and have undecided rows")
    for r in e['h']: print('      ',r['reader'].split('/')[-1],'|',r['held'][:200],'| definite' if r['definite'] else '')
    if '-v' in sys.argv:
        for k,v in bad.most_common(15): print('   ',v,*k)
