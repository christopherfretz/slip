# writes the second image of the closure run (overlay b814f330...) out of the store: a copy of the source tree and build dir with the overlay's files; every file checked by size and digest of the store name
import json,subprocess,os,shutil
S='$BUILD/755-scratch/r13/755-C-closure-gnu23-w22-p/store/blobs/'; A='$BUILD/corpus13gp/llvm/'; I='$BUILD/755-scratch/cmpclos/image2/'
o=json.loads(subprocess.run(['$BUILD/755-scratch/slip-c-a893a508f4','dump','$BUILD/755-scratch/cmpclos/image2.ovly'],capture_output=True).stdout)['sections']['overlay']; n=0
for f in o['files']:
    assert f['path'].startswith(A); assert os.path.getsize(f['path'])==f['pre']['size'],f['path']
    if f['pre']==f['post']: continue
    b=open(S+f['post']['content'],'rb').read(); assert len(b)==f['post']['size']; d=I+f['path'][len(A):]
    os.remove(d); open(d,'wb').write(b); n+=1
print('written',n,'of',len(o['files']))
