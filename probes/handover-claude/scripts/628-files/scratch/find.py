import sys,os,json,subprocess
for d in sys.argv[1:]:
    for r,_,fs in os.walk(d+'/store/shards'):
        if '/verify' not in r: continue
        for f in fs:
            j=json.loads(subprocess.run(['$BUILD/628-scratch/slip-f1a','dump',r+'/'+f],capture_output=True,text=True).stdout)
            v=j['sections'].get('verdict',{})
            if v.get('kind')=='mismatch':
                for x in v['findings']: print(os.path.basename(d),x['kind'],x['name'],json.dumps({k:y for k,y in (x.get('where') or {}).items()})[:0], 'total',v['total'])
            print('   refused_relax:',json.dumps({k:s for k,s in j['sections'].items() if 'relax' in k or 'unwaived' in k or 'refus' in k})[:400])
