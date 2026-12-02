# usage: mutate.py NAME WORKTREE ; applies one mutant, prints the file it changed
import sys
WT = sys.argv[2].rstrip('/') + '/'
MB = 'crates/slip_refactor/src/relocate/members.rs'
M = {}
EXTRA = {}
add_old = """fn add_unnamed(st: &mut OpeningState, lo: u64, hi: u64, (key, flags, scope): UnnamedKey) {
    st.unnamed_set.insert(UnnamedUnit { lo, hi, key, flags });
"""
# U1: a Vec::contains dedup inside add_unnamed (per-opening list).
M['U1'] = (MB, add_old, """fn add_unnamed(st: &mut OpeningState, lo: u64, hi: u64, (key, flags, scope): UnnamedKey) {
    let zz_u = UnnamedUnit { lo, hi, key, flags };
    if !st.zz_unnamed_seen.contains(&zz_u) {
        st.zz_unnamed_seen.push(zz_u.clone());
    }
    st.unnamed_set.insert(zz_u);
""")
EXTRA['U1'] = (MB, """    unnamed_set: BTreeSet<UnnamedUnit>,
""", """    unnamed_set: BTreeSet<UnnamedUnit>,
    zz_unnamed_seen: Vec<UnnamedUnit>,
""")
# U2: a Vec::contains dedup inside unnamed_list.
ul_old = """    for u in set {
        if let Some(prev) = out.last()
"""
M['U2'] = (MB, ul_old, """    for u in set {
        if out.contains(&u) {
            continue;
        }
        if let Some(prev) = out.last()
""")
# B1: a dedup in build_anon_union_objects scanning every object recorded so far.
b_old = """        if ast.decls.get(rec_ent).name().is_empty() {
            map.entry(rec_ent).or_default().push(ent);
"""
M['B1'] = (MB, b_old, """        if ast.decls.get(rec_ent).name().is_empty() {
            if map.values().any(|objs| objs.contains(&ent)) {
                continue;
            }
            map.entry(rec_ent).or_default().push(ent);
""")
r1_old = """            let d_start = partition_point_counted(
                &file_pp.defs_undefs,
                |&lo| lo < body_lo,
                pp_barrier_checks,
            );
"""
M['R1'] = (MB, r1_old, """            let d_start = file_pp.defs_undefs.iter().take_while(|&&lo| lo < body_lo).count();
""")
OWN = 'crates/slip_refactor/src/relocate/ownership.rs'
own_anchor = """        program_wide_keys.insert(pre_key);
        by_file.entry(file).or_default().entities.entry(pre_key).or_insert(OwnershipEntry {"""
M['A2'] = (OWN, own_anchor, """        if !seen_list.contains(&pre_key) {
            seen_list.push(pre_key);
        }
""" + own_anchor)
EXTRA['A2'] = (OWN, "    let mut program_wide_keys: HashSet<Digest> = HashSet::new();\n",
    "    let mut program_wide_keys: HashSet<Digest> = HashSet::new();\n    let mut seen_list: Vec<Digest> = Vec::new();\n")
name = sys.argv[1]
f, old, new = M[name]
p = WT + f
s = open(p).read()
assert s.count(old) == 1, (name, s.count(old))
s = s.replace(old, new)
if name in EXTRA:
    _, o2, n2 = EXTRA[name]
    assert s.count(o2) == 1, (name, 'extra', s.count(o2))
    s = s.replace(o2, n2)
open(p, 'w').write(s)
print(f)
