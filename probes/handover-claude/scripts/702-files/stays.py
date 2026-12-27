import json,sys
for a in sys.argv[1:]:
    s=json.load(open(a+'/summary.json')); c=s['rounds'][0]['site_ladders']['judged_control']
    print('==',a.split('wp609-')[-1],s['stop_reason'],'stays',len(c['stays']))
    for st in c['stays']:
        rs=st['unpublished']['readers']; print(' refused',len(rs)); 
        for r in rs: print('   ',r['main'].split('/')[-1],[json.dumps({k:v for k,v in (w.get('evidence') or {}).items()} if isinstance(w.get('evidence'),dict) else w)[:260] for w in r['rows']][:3])
        for u in st['units']: print('   unit',u['reason'],u['name'])
        for f in st['files']: print('   file',f['main'].split('/')[-1],f['reason'],f['why'],f['held'])
