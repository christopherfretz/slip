# cmpv.py <tagA> <tagB>: per program: outcome, judgments, published patch
import json,sys,os,re,hashlib
def rd(t,n):
    d=f'$BUILD/tokdef/{t}/{n}'
    try: q=json.load(open(d+'/q'))
    except Exception: return None
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
    p='\n'.join(l for l in p.split('\n') if l[:1] in('+','-') and l[:3] not in('+++','---'))
    return q['stop_reason'],q.get('judge_rounds'),hashlib.sha1(p.encode()).hexdigest()[:8] if p else '-'
a,b=sys.argv[1:3]; same=0; out={}
for n in sorted(set(os.listdir('$BUILD/tokdef/'+a))&set(os.listdir('$BUILD/tokdef/'+b))):
    x,y=rd(a,n),rd(b,n)
    if x==y: same+=1
    else:
        c,s,m=n.rsplit('-',2); out.setdefault((c,m,x,y),[]).append(s)
print('same',same)
for (c,m,x,y),s in sorted(out.items(),key=str): print(c,m,'/'.join(s),x,'=>',y, '' if x and x[2]==(y or x)[2] else 'IMAGE', 'LOSS' if x and x[2]!='-' and y and x[2]!=y[2] else '')
