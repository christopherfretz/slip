import json,subprocess,os,sys,collections
S='$BUILD/755-scratch/r13/755-C-closure-gnu23-w22-p/store'
o=json.loads(subprocess.run(['$BUILD/755-scratch/slip-c-a893a508f4','dump','$BUILD/755-scratch/cmpclos/image2.ovly'],capture_output=True).stdout)['sections']['overlay']
F=o['files']; print(len(F),o['edits'],list(o)); miss=0; n=0
for f in F:
    c=f['post']['content']
    ps=[S+'/blobs/'+c,S+'/blobs/'+c[:2]+'/'+c]; p=[x for x in ps if os.path.exists(x)]
    if not p: miss+=1
    elif os.path.getsize(p[0])!=f['post']['size']: print('size',f['path'])
print('missing blobs',miss,'changed',sum(f['pre']!=f['post'] for f in F))
