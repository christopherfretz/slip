import re,json,sys,collections
def load(f):
  E=collections.defaultdict(set); fixed=collections.defaultdict(set); rows=0; site=collections.defaultdict(set)
  for l in open(f):
    k,file,cls,s,h,rs=l.rstrip('\n').split('\t')
    if k!='35': continue
    rows+=1
    a=re.search(r'Digest\((\w+)\)',h); b=re.search(r'Digest\((\w+)\)',rs)
    if a and b:
      if a[1]!=b[1]: E[a[1]].add(b[1]); site[(a[1],b[1])].add((file.split('/')[-1],int(s)))
    elif a: fixed[a[1]].add(re.sub('.*=','',rs))
    elif b: fixed['found:'+b[1]].add(h)
  return E,fixed,rows,site
def close(E,S,steps=None):
  L=[set(S)]; seen=set(S)
  while True:
    n={b for a in L[-1] for b in E.get(a,())}-seen
    if not n or (steps and len(L)>steps): break
    seen|=n; L.append(n)
  return seen,L
def stays(p): return {l.split('\t')[3]:l.split('\t')[2] for l in open(p) if l.count('\t')>3}
def undirected(E):
  U=collections.defaultdict(set)
  for a,v in E.items():
    for b in v: U[a].add(b); U[b].add(a)
  return U
if __name__=='__main__':
  N={}
  for f in ['f-noopen.txt','f-open1.txt','f-open2.txt','f-open3.txt']: N.update(json.load(open(f+'.names')))
  S='$BUILD/corpus755/llvm/migrate/'; A=S+'llvm-mason-297733-1798120222383156748/migrate-store/'; B=S+'llvm-mason-4102292-1798122870457006738/migrate-store/'
  for lab,f,st in [('without opening, plan 1','f-noopen.txt',B+'stay-explain.1'),('opened, plan 1','f-open1.txt',A+'stay-explain.1'),('opened, plan 2 (first stay)','f-open2.txt',A+'stay-explain.2'),('opened, plan 3 (whole files)','f-open3.txt',A+'stay-explain.3'),]:
    E,fx,rows,site=load(f); s=stays(st)
    print('==',lab,'rows',rows,'holders',len(E),'edges',sum(map(len,E.values())),'candidates',len({b for v in E.values() for b in v}),'fixed/pinned',len(fx),'names',len(N))
    one,_=close(E,s,1); al,L=close(E,s); u,UL=close(undirected(E),s)
    print('  a',len(s),'b',len(one),'c',len(al),'steps',[len(x) for x in L],'| both ways',len(u),[len(x) for x in UL])
    if len(s)<10:
      for x in list(one-set(s))[:30]: print('     +1',N.get(x,x))
      for x in s: print('    stay',s[x],'names',[N.get(y,y) for y in list(E.get(x,()))[:10]],len(E.get(x,())),'named by',len([1 for a in E if x in E[a]]))
    # what any single stay would cost
    z=sorted(((len(close(E,{a})[0])-1,len(E[a]),N.get(a,a)) for a in E),reverse=True)
    import statistics as t
    q=[x[0] for x in z]; o=sorted((x[1] for x in z),reverse=True)
    print('  per single holder: one step median',t.median(o),'max',o[0],'>10:',sum(x>10 for x in o),'| fixpoint median',t.median(q),'max',q[0],'>10:',sum(x>10 for x in q),'>100:',sum(x>100 for x in q))
    print('   top',z[:6])
