import json,sys,collections
def rows(q):
    o={}
    def w(x):
        if isinstance(x,dict):
            for r in x.get('stopped_by_verify_alone') or []:
                if isinstance(r,dict):
                    for y in r.get('rows',[]):
                        p=y.get('pre') or {}; z=y.get('post') or {}
                        o.setdefault((y['kind'],p.get('what') or z.get('what') or '',(p.get('path') or z.get('path') or y.get('file') or '').split('/src/')[-1].split('include/')[-1],p.get('line') or z.get('line'),p.get('node') or ''),set()).add(r['main'].split('/')[-1])
            for v in x.values(): w(v)
        elif isinstance(x,list):
            for v in x: w(v)
    w(q); return o
if __name__=='__main__':
    for f in sys.argv[1:]:
        q=json.load(open(f)); o=rows(q); print(f,q.get('stop_reason'),len(o),'places')
        for k,v in sorted(o.items(),key=lambda t:-len(t[1]))[:14]: print('  ',len(v),k)
