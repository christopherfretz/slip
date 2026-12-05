import sys, collections
ATTR = {"unav":"availability","sfut":"availability","fut":"availability","obs":"availability","bare":"availability","err":"error","warn":"warning","reinit":"reinitializes","tacq":"try_acquire_capability","tacqs":"try_acquire_shared_capability","ptt":"pointer_with_type_tag","att":"argument_with_type_tag"}
rows=[l.rstrip('\n').split('\t') for l in open(sys.argv[1]) if not l.startswith('#')]
hdr=rows[0]; rows=rows[1:]
H={h:i for i,h in enumerate(hdr)}
out=[]
for r in rows:
    g=lambda k:r[H[k]]
    if g('owner')=='-' or g('clang')!='SR': continue
    fam,spell=g('shape').split('-')[:2]
    a=ATTR[fam]
    shown={'cxxgnu':'gnu::'+a,'cxxclang':'clang::'+a}.get(spell,a)
    if g('owner')=='WP-284' and g('kiln19')=='SR': src='k19'; d=g('kiln19_error')
    elif g('kiln22')=='SR': src='k22'; d=g('kiln22_error')
    else:
        src='clang'; d=g('clang_error').replace("'%s'"%a,"'%s'"%shown,1)
    out.append((g('shape'),g('owner'),spell,src,d,g('clang_error'),g('kiln22_error')))
for o in out: print('\t'.join(o))
