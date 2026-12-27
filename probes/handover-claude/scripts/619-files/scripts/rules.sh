. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/619t; cd $BUILD/wt/619t; A=$BUILD/619-scratch/a
[ -z "$(git status --porcelain)" ] || { echo dirty; exit 1; }
git apply $A/o2.diff || exit 3
python3 - <<'P'
p='crates/slip_digest/src/subst.rs'; s=open(p).read()
def r(a,b):
    global s
    assert s.count(a)==1,a; s=s.replace(a,b)
r("        && (!zz('d') ||","        && (!zz('c') || zz_cert(ast, id))\n        && (!zz('d') ||")
r("        } else if completed && row.flags & REF_UNRESOLVED != 0 {\n            s.uv(4);\n","        } else if completed && row.flags & REF_UNRESOLVED != 0\n            && !(zz('v') && ast.written_refs.subst_route_state(row) == slip_kiln::kiln::ast::written_refs::RouteState::Incomplete)\n        {\n            s.uv(4);\n            if zz('v') { attempt::lookup(w, s, row); }\n            if std::env::var_os(\"ZZ_SPLIT\").is_some() { zz_split(ast, id, row); }\n")
s+='''
fn zz_cert(ast: &Ast, id: SubstKeyId) -> bool {
    thread_local!(static C: std::cell::RefCell<(usize, usize, Vec<bool>)> = const { std::cell::RefCell::new((0, 0, Vec::new())) });
    C.with_borrow_mut(|c| {
        let at = (std::ptr::from_ref(ast) as usize, ast.written_refs.subst_key_len());
        if (c.0, c.1) != at { *c = (at.0, at.1, ast.written_refs.subst_certified(ast)); }
        c.2[id.index()]
    })
}
fn zz_split(ast: &Ast, id: SubstKeyId, row: &slip_kiln::kiln::ast::written_refs::SubstRef) {
    let r = &ast.written_refs;
    let own = r.subst_key(id).unaccounted().map_or(-1, i64::from);
    let region = r.subst_unaccounted_region_entries(ast, id).count();
    let unlinked = r.subst_delegations(id).iter().filter(|&&d| r.subst_delegation_key(d).is_none() && !r.is_delegation_trivial(ast, d)).count();
    eprintln!("ZZSPLIT key={} own={own} region={region} misses={} unlinked={unlinked} cert={} routes={:?}/{}", id.index(), r.subst_misses(id), zz_cert(ast, id), r.subst_route_state(row), r.subst_routes(row).len());
}
'''
open(p,'w').write(s)
p='crates/slip_digest/src/subst/attempt.rs'; s=open(p).read(); r("\nfn lookup(w: &mut Walk","\npub(super) fn lookup(w: &mut Walk"); open(p,'w').write(s)
P
git diff > $A/rules.diff
nice -n 10 bash $BUILD/heavy.sh cargo build --release -p slip_cli > $A/rules.log 2>&1 && cp $BUILD/target/619t/release/slip $A/slip-zz2; echo rules $?; grep -A9 "^error" $A/rules.log | head -60
git checkout -q crates/slip_digest/src; git status --short
# R1 = 0, R2 = c, R3 = none (number + roots), R4 = v; n narrow, w wide
for x in "r1n 0" "r1w 0w" "r2n c" "r2w cw" "r3n x" "r3w w" "r4n v" "r4w vw" "r14n 0v" "r14w 0vw" "r24n cv"; do set -- $x; printf '#!/bin/sh\nZZ_MUT=%s exec %s/slip-zz2 "$@"\n' "$2" $A > $A/slip-$1; chmod +x $A/slip-$1; done
