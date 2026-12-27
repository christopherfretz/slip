# places.py <run A> <run B> <judgment>: places not confirmed/blinded alike between two runs, with the text
import json,sys,collections
a,b=({(s['path'],s['lo'],s['hi'],s['slot']):s for s in json.load(open(f'$BUILD/f7/dt/{t}/rounds/site-ladders-{9223372036854775808+int(sys.argv[3])}.json'))['site_ladders']['sites']} for t in sys.argv[1:3])
print(collections.Counter(s['comparison'] for s in a.values()),collections.Counter(s['comparison'] for s in b.values()))
for k in sorted(set(a)|set(b)):
    x,y=a.get(k,{}).get('comparison'),b.get(k,{}).get('comparison')
    if x!=y or 'unobserved' in (x,y): print(x,'->',y,k[0].split('/')[-1],k[1],open(k[0],'rb').read()[k[1]-10:k[2]+12].decode(errors='replace').replace('\n',' ')[:90],b.get(k,{}).get('base_readers'),b.get(k,{}).get('refutations'))
