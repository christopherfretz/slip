# usage: mutate2.py NAME WORKTREE ; reviewer's mutants plus the implementer's (zz_review-239_base_mutate.py)
import sys, runpy
WT = sys.argv[2].rstrip('/') + '/'
MB = 'crates/slip_refactor/src/relocate/members.rs'
MINE = {}
# S1 (static_assert / using-directive path, Pass 3a): a dedup scanning the opening's
# keyless_ents before recording a content-keyed unnamed unit.
s1_old = """                    Err(why) => {
                        st.record_keyless(ast, (mlo, mhi), is_macro, unit_ent, why.clone());
                        if why.is_none()
                            && let Some(ukey) = unnamed_content_key(ast, keys, unit_ent)
                        {
                            add_unnamed(st, mlo, mhi, ukey);
                        }
"""
s1_new = """                    Err(why) => {
                        let zz_dup = st.keyless_ents.iter().any(|e| *e == (mlo, mhi, unit_ent));
                        st.record_keyless(ast, (mlo, mhi), is_macro, unit_ent, why.clone());
                        if why.is_none()
                            && !zz_dup
                            && let Some(ukey) = unnamed_content_key(ast, keys, unit_ent)
                        {
                            add_unnamed(st, mlo, mhi, ukey);
                        }
"""
MINE['S1'] = (MB, s1_old, s1_new)
# N1 (static union / union in namespace {}): anon_union_object_keys finds the unit's
# objects by scanning the map instead of a hash lookup.
n1_old = """    let Some(objs) = anon_union_objects.get(&unit_ent) else {
        return Vec::new();
    };
"""
n1_new = """    let Some((_, objs)) = anon_union_objects.iter().find(|(k, _)| **k == unit_ent) else {
        return Vec::new();
    };
"""
MINE['N1'] = (MB, n1_old, n1_new)
import os
D = int(os.environ.get('ZZ_D', '512'))

# P1 (Q1, natural): innermost_opening walks back over earlier sibling slots before
# jumping to the parent; quadratic in the siblings of ONE opening, counted in steps.
pw_old = """        cur = slots[i].parent;
    }
    None
}
"""
MINE['P1'] = (MB, pw_old, """        cur = if i > 0 && slots[i].parent.is_some() && slots[i - 1].parent == slots[i].parent {
            Some(i - 1)
        } else {
            slots[i].parent
        };
    }
    None
}
""")
# P2 (Q1, tuned): the same sibling walk on 1 call in D (by offset), a small-constant
# counted quadratic.
MINE['P2'] = (MB, pw_old, """        cur = if i > 0
            && (lo / 8) %% %d == 0
            && slots[i].parent.is_some()
            && slots[i - 1].parent == slots[i].parent
        {
            Some(i - 1)
        } else {
            slots[i].parent
        };
    }
    None
}
""" % D)
name = sys.argv[1]
if name not in MINE:
    sys.argv = ['zz_review-239_base_mutate.py', name, WT]
    runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'zz_review-239_base_mutate.py'), run_name='__main__')
    sys.exit(0)
f, old, new = MINE[name]
p = WT + f
s = open(p).read()
assert s.count(old) == 1, (name, s.count(old))
open(p, 'w').write(s.replace(old, new))
print(f)
