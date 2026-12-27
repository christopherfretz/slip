# open.py <slip> <case dir>...: open rows and their sites
import sys,json,subprocess,glob
for d in sys.argv[2:]:
    for f in sorted(glob.glob(d+'/st/shards/*/verify.*/*.shard')):
        j=json.loads(subprocess.run([sys.argv[1],'dump',f],capture_output=True,text=True).stdout)['sections']
        v=j.get('verdict') or {}; sites={s['key']:s for s in j.get('sites') or []}
        print('##',d.split('/')[-1],f.split('verify.')[1][:19],v.get('kind'),v.get('total'))
        for x in v.get('findings',[]):
            if x.get('pre')!=x.get('post'):
                s=sites.get(x.get('key')); print('   ',x['name'][:170],'|',s and (s['holders'],s['further']))
