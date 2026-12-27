import re,sys,collections
# program std budget: per tool stop, stays, last, movers, patch equal to main
rows=collections.OrderedDict()
import ast
for l in open(sys.argv[1]):
    m=re.match(r"(\S+) (\S+) (\d+) (\S+) (\S+) (\S+) (\[.*?\]) (\d+) (-|\[.*?\]) (\[.*\]) (\S+) (\S+) value (.*)$",l)
    if not m: print('??',l[:200]); continue
    n,s,b,t,stop,r,st,last,o,names,mv,p,v=m.groups(); rows.setdefault((n,s,int(b)),{})[t]=(stop,ast.literal_eval(st),int(last),mv,p,v,int(r))
def c(st):
    o=[]; 
    for x in st:
        if o and o[-1][0]==x: o[-1][1]+=1
        else: o.append([x,1])
    return ','.join(f'{x}x{k}' if k>2 else ','.join([str(x)]*k) for x,k in o)
for k,d in rows.items():
    m=d['main']; out=[]
    for t,x in d.items():
        pub='P' if x[4]!='empty' else '-'
        out.append(f"{t}: {pub} [{c(x[1])}]+{x[2]}={x[6]} mv{x[3]}"+('' if t=='main' else ' same' if x[4]==m[4] else ' LOST' if x[4]=='empty' else ' GAIN' if m[4]=='empty' else ' other')+('' if len(set(x[5].split('->')))==1 else ' WRONG '+x[5]))
    print(*k,'|',' | '.join(out))
