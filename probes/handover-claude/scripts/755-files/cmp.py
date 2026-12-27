import re,os
def r(s):
    p=f'$BUILD/755-accept/{s}.tests.log'
    if not os.path.exists(p): return None
    t=open(p,errors='replace').read(); g=lambda w:set(re.findall(r'^\[ *'+w+r' *\] ([\w/]+\.[\w/]+)',t,re.M))
    m=re.search(r'\[=+\] (\d+) tests from (\d+)',t)
    return dict(run=g('RUN'),ok=g('OK'),skip=g('SKIPPED'),fail=g('FAILED'),told=m and m[0])
for c in('gcc','clang'):
    b=r(c+'-before')
    for s in('before','control','after','after-macros'):
        x=r(f'{c}-{s}')
        if not x: print(c,s,'no test log'); continue
        print(c,s,{k:len(x[k]) for k in('run','ok','fail','skip')},'no end' if x['run']-x['ok']-x['skip']-x['fail'] else '','names differing from before',{k:sorted(x[k]^b[k])[:5] for k in('run','ok','fail','skip') if x[k]!=b[k]} or 'none')
