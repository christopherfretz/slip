import re,sys
for m in sys.argv[1:]:
    t=open(m+'.out').read(); L=[x for x in t.split('\n') if x.startswith('TOTAL')]; K=re.findall(r'(entities|paired|names compared|uses|one against two|other number|unpaired|other spelling once the root is replaced|alike|unread) (\d+)(?: (\d+))?',"\n".join(L)); c={}
    for k,a,b in K: x=c.setdefault(k,[0,0]); x[0]+=int(a); x[1]+=int(b or 0)
    print(m,'files',t.count('#### '),'with counts',len(L),'FAILED',t.count(' FAILED '),'Traceback',t.count('Traceback'),{k:(v if v[1] else v[0]) for k,v in c.items()})
    print('  sections of the program / files with several objects, source',[sum(map(int,z)) for z in zip(*re.findall(r'SECTIONS source of the program (\d+) with several objects (\d+)',t))],'image',[sum(map(int,z)) for z in zip(*re.findall(r'SECTIONS image of the program (\d+) with several objects (\d+)',t))])
    for b in t.split('#### ')[1:]:
        n=b.split('\n')[0]; x=re.search(r'^TOTAL.*',b,re.M)
        if not x or not re.search(r'one against two 0 other number 0 unpaired 0 other spelling once the root is replaced 0 alike 0 ',x[0]): print('  !!',n,(x[0] if x else b[:300])); [print('       ',l[:420]) for l in re.findall(r'^(?:SPELL|one name against|entities with another).*',b,re.M)[:8]]
