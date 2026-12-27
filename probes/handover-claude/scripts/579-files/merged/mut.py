# ZZ_MUT=<n>, ZZ_REACH=<log>; never committed
f='$BUILD/wt/579/crates/slip_refactor/src/relocate/requalify/spell.rs'; s=open(f).read()
def r(a,b,n=1):
    global s
    assert s.count(a)==n,(s.count(a),a); s=s.replace(a,b)
r('    checked(ask, out.candidate).map(','    checked_zz(3, ask, out.candidate).map(')
r('(candidate.spelling, stringized))','(candidate.spelling, stringized))')
r('    checked(ask, candidate.candidate).map(|candidate| (','    checked_zz(13, ask, candidate.candidate).map(|candidate| (')
r('(built.rung, checked(ask, built.candidate))','(built.rung, checked_zz(12, ask, built.candidate))')
r('vec![(rank, checked(ask, spelling))]','vec![(rank, checked_zz(11, ask, spelling))]')
r('spellings.push((rung, checked(ask, candidate)));','spellings.push((rung, checked_zz(4, ask, candidate)));')
r('fn checked(ask: &Ask<\'_>, candidate: JudgeSpelling) -> Result<JudgeSpelling, Why> {','''fn checked(ask: &Ask<'_>, candidate: JudgeSpelling) -> Result<JudgeSpelling, Why> {
    checked_zz(99, ask, candidate)
}
fn checked_zz(n: u32, ask: &Ask<'_>, candidate: JudgeSpelling) -> Result<JudgeSpelling, Why> {''')
r('    if declares_unqualified(ast, ask.terminal) {','''    if declares_unqualified(ast, ask.terminal) && {
        if let Some(p) = std::env::var_os("ZZ_REACH") {
            use std::io::Write as _;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap();
            writeln!(f, "caller {n} role {:?} tier {:?} head {}", ast.written_refs.get(ask.terminal).role, ask.tier, ask.head).unwrap();
        }
        !zz(n)
    } {''')
r('''    if row.qualifier.link() != QualLink::None {
        return false;
    }
    let Some(declared) = refs.declared(id) else {
        return false;
    };''','''    if zz(1) { return false; }
    if !zz(10) && row.qualifier.link() != QualLink::None {
        return false;
    }
    let Some(declared) = refs.declared(id) else {
        return zz(2);
    };''')
r('        RefRole::Redecl => true,\n        RefRole::Elaborated => {','        RefRole::Redecl => !zz(5),\n        RefRole::Elaborated => {\n            if zz(6) { return false; }\n            if zz(8) { return true; }')
r('        RefRole::SpecTarget => {\n            let lexical','        RefRole::SpecTarget => {\n            if zz(7) { return false; }\n            if zz(9) { return true; }\n            let lexical')
s+='\nfn zz(n: u32) -> bool {\n    std::env::var("ZZ_MUT").is_ok_and(|v| v == n.to_string())\n}\n'
open(f,'w').write(s)
