import json,sys
def steps(q):
    o=[]
    def w(x):
        if isinstance(x,dict):
            if 'judged_control' in x:
                j=x['judged_control']; 
                for s in j.get('stays',[]):
                    rd=s.get('unpublished',{}).get('readers',[])
                    f=sorted({(r['reason'],(r.get('evidence') or {}).get('kind') or '') for x_ in rd for r in x_['rows']}); st=sorted({(t['path'].split('/src/')[-1],t['lo'],t['hi']) for x_ in rd for r in x_['rows'] for t in r['sites']})
                    o.append(dict(units=[u['name'].replace('legacy::','')+':'+u['reason'] for u in s['units']],files=[str(f_)[-60:] for f_ in s['files']],why=f,sites=st))
                o.append({'refused':j.get('refused_stay'),'look':j.get('kept_lookups')})
            for v in x.values(): w(v)
        elif isinstance(x,list):
            for v in x: w(v)
    w(q); return o
if __name__=='__main__':
    for d in sys.argv[1:]:
        print(d); [print('  ',s) for s in steps(json.load(open(d+'/q')))]
