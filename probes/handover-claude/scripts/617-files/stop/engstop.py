import json,collections,pathlib,sys
def g(b): return 'dtor' if b=='out_dtor' else 'vla' if b.startswith('out_vla') else 'complete' if b in('in_dtor','in_vla','in_vlatype') else 'closure'
for lab in sys.argv[1:]:
    c=collections.Counter(); e={}
    for l in open(f'$BUILD/617-scratch/hard-{lab}.jsonl'):
        r=json.loads(l)
        if not r['name'].endswith('right') or r['st']!='nothing': continue
        d=pathlib.Path('$BUILD/617-scratch/hard')/lab/(''.join(x if x.isalnum() else '_' for x in r['name']+r['std'])+'jud')
        j=json.loads((d/'s.json').read_text()); u=j.get('unaccepted') or j.get('reader_not_accepted') or j.get('held_back')
        k=(g(r['name'].split('|')[1]),j.get('stop_reason'),len(j.get('rounds') or []),json.dumps((j.get('stayer_census') or {}).get('pinned_by_class'))); c[k]+=1; e[k]=str(d)
    for k,v in c.most_common(): print(lab,v,*k,e[k])
