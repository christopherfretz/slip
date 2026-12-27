"""Units that end with a refusal of the extract, by cause word: marks.py <summary.json> ..."""
import json,re,sys,collections
for f in sys.argv[1:]:
    s=json.load(open(f)); c=collections.Counter(); names={}
    for r in s.get('rounds',[]):
        for l in (r.get('fold_error_detail') or '').split('\n'):
            m=re.match(r'observer (.*?) has errors: (\S+?): (.*)',l)
            if m:
                w=re.search(r'not whole \(([a-z-]+)',m[3]); k=(m[2],w[1] if w else m[3][:60]); c[k]+=1; names.setdefault(k,m[1])
    print(f,'stop',s.get('stop_reason'),'rounds',len(s.get('rounds',[])),'unparsed',[r.get('unparsed') for r in s.get('rounds',[])])
    for k,n in c.most_common(): print('  ',n,*k,'| first',names[k].split('/')[-1])
    if not c: print('   no unit has an extract error')
