import json,sys,os,glob
for d in sorted(glob.glob('w-'+sys.argv[1]+'/*-engine')):
    if len(sys.argv)>2 and os.path.basename(d)[:2] not in sys.argv[2].split(','): continue
    r=json.load(open(d+'/q'))['rounds'][-1]['site_ladders']; c=r['judged_control']
    print('==',os.path.basename(d),c['stop'])
    for l in open(d+'/err'):
        if l.startswith('stays'): print('  ',l.strip().replace('$BUILD/590-scratch/run/'+d+'/src/',''))
    for x in (c.get('unpublished') or {}).get('readers',[]):
        for row in x['rows']:
            e=row.get('evidence') or {}
            if isinstance(e,str): e={'message':e}
            print('     ',os.path.basename(x['main']),row['reason'],[ (os.path.basename(s['path']),s.get('lo'),s.get('hi')) for s in row.get('sites',[]) if 'path' in s],e.get('kind'),e.get('message') or [((e.get(k) or {}).get('node'),(e.get(k) or {}).get('what'),os.path.basename((e.get(k)or{}).get('path',''))) for k in('pre','post')])
