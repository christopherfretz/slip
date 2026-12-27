import re,sys,glob,os
for f in sorted(glob.glob('w-'+sys.argv[1]+'/*engine')):
    print('==',os.path.basename(f))
    for l in open(f+'/err'):
        if not l.startswith('DBG'): continue
        l=re.sub(r'\[((?:\d+, )*\d+)\]',lambda m:os.path.basename(bytes(map(int,m.group(1).split(', '))).decode()),l)
        print('  ',l.strip()[4:])
