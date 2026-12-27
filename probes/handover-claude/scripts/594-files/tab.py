"""tab.py <run output>...: one line per program and mode."""
import re,sys
for f in sys.argv[1:]:
    print('##',f); 
    for b in re.split(r'(?m)^(?=\S+ (?:ord|lad): )',open(f).read()):
        L=b.splitlines()
        if not L or ': exit' not in L[0]: continue
        m=re.match(r'(\S+ \S+): exit (\d+) stop=(\S+) rounds=(\d+) movers=(\d+) stayers=(\d+) pre=(\S+)',L[0]); r=[]
        for l in L[1:]:
            t=l.strip()
            if t.startswith('round') and 'sites=' in t: r.append(t.split('sites=')[1])
            if 'fold_error=' in t: r.append('FE '+re.sub(r'$BUILD\S*src/','',t.split('has errors: ')[-1])[:75])
            if t.startswith(('IMAGE','VERIFY','refuted')): r.append(re.sub(r'$BUILD\S*src/','',t)[:170])
            if 'panicked' in t: r.append(t[:150])
        print(f"{m[1]:20} x{m[2]} {m[3]:14} mv{m[5]} st{m[6]} pre{m[7]} | "+' | '.join(r))
