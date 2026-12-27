import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
fs=glob.glob('$BUILD/755-scratch/parsep-store/shards/*/map.0/*.shard')
f=lambda p:json.loads(subprocess.run(['nice','$BUILD/755-scratch/slip-c-a893a508f4','dump',p],capture_output=True).stdout)['sections']
n=collections.Counter()
with ThreadPoolExecutor(6) as e:
    for p,s in zip(fs,e.map(f,fs)):
        o=s['outcome']; n[o['status']]+=1
        if o['status']!='ok' or o['errors']:
            m=[i['path'] for i in s.get('inputs',[]) if i['path'].endswith(('.cpp','.c','.cc'))]
            print(o['status'],o['errors'],(m or ['?'])[0].split('/src/')[-1],'|',str(o['message'])[:400]); 
            if len(sys.argv)>1: print({k:json.dumps(v)[:300] for k,v in s.items() if k!='inputs'})
print(len(fs),dict(n))
