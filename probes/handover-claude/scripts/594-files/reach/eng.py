import re
t=open('r.py').read()
t=t.replace("(('before','$BUILD/594-scratch/slip-merge'),('after','$BUILD/594-scratch/slip-fix'))","(('eng','$BUILD/scratch/inj/slip-eng'),)").replace("for mode in ([],['--site-ladders'])","for mode in (['--judged-control','--judge-rounds','40'],)").replace("[:330]","[:1500]")
exec(t)
