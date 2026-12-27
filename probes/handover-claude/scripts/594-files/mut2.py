"""On top of mut1.py: trace to the file $D594; switches first (Kiln's component rows), clamp (body bounds of an argument-written opening)."""
import re; R='$BUILD/wt/594/crates/slip_refactor/src/relocate/members.rs'
s=open(R).read()
def sub(a,b,n=1):
    global s; assert s.count(a)==n,(s.count(a),a); s=s.replace(a,b)
s=re.sub(r'eprintln!\("D594 ',r'd594!("',s)
sub('/// One view of an opening in a file:','''macro_rules! d594 { ($($t:tt)*) => { if let Some(p) = std::env::var_os("D594") { use std::io::Write; writeln!(std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap(), $($t)*).unwrap(); } } }
fn m594(n: &str) -> bool { std::env::var("M594").is_ok_and(|v| v.split(',').any(|x| x == n)) }

/// One view of an opening in a file:''')
sub('''    let m594 = |n: &str| std::env::var("M594").is_ok_and(|v| v.split(',').any(|x| x == n));
''','''    let outer_of = |outer: DeclId, inner: DeclId| if m594("first") {
        match (ast.namespace_def(outer), ast.namespace_def(inner)) {
            (Some(o), Some(i)) => o.first_decl == i.first_decl && o.component_index < i.component_index,
            _ => false,
        }
    } else {
        component_chain(ast, sm, inner).contains(&outer)
    };
''')
sub('component_chain(ast, sm, cand.decl).contains(&prev.decl)','outer_of(prev.decl, cand.decl)')
sub('component_chain(ast, sm, prev.decl).contains(&cand.decl)','outer_of(cand.decl, prev.decl)')
sub('''    let Some((body_file, brace_lo, brace_hi)) = file_span_offsets(sm, ext.body) else {
        return decline(role, RoleGap::BraceElsewhere);
    };
''','''    let Some((body_file, brace_lo, brace_hi)) = file_span_offsets(sm, ext.body) else {
        return decline(role, RoleGap::BraceElsewhere);
    };
    let (brace_lo, brace_hi) = if m594("clamp") && ext.body.lo.is_macro() && ext.body.hi.is_macro()
        && brace_lo <= open_offset && close_offset <= brace_hi { (open_offset, close_offset) } else { (brace_lo, brace_hi) };
''')
open(R,'w').write(s)
