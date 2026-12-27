"""On top of mut2.py: switch whole: a whole-macro opening whose braces lie outside the range of its text takes the invocation's range."""
R='$BUILD/wt/594/crates/slip_refactor/src/relocate/members.rs'
s=open(R).read()
def sub(a,b):
    global s; assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
sub('''    let Some((file, open_offset, close_offset)) = file_span_offsets(sm, ext.full) else {
        return decline(role, RoleGap::SpansInclusions);
    };
''','''    let Some((file, open_offset, close_offset)) = file_span_offsets(sm, ext.full) else {
        return decline(role, RoleGap::SpansInclusions);
    };
    let (open_offset, close_offset) = match file_span_offsets(sm, ext.body) {
        Some((bf, lo, hi)) if m594("whole") && bf == file && ext.full.lo.is_macro() && ext.full.hi.is_macro()
            && (lo < open_offset || close_offset < hi) => (lo, hi),
        _ => (open_offset, close_offset),
    };
''')
open(R,'w').write(s)
