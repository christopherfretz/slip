import re
W='$BUILD/wt/594/crates/slip_refactor/src/relocate/'
src=open('$NOTES/594-files/mutants.py').read()
ns={}; exec(src[src.index("M='slip"):src.index("want=")],ns)
m=W+'members.rs'; b=W+'body.rs'; o=W+'macro_openings.rs'
def ed(f,*r):
    s=open(f).read()
    for x,y in r:
        assert s.count(x)==1,(f,s.count(x),x[:60]); s=s.replace(x,y)
    open(f,'w').write(s)
q=lambda n:f'super::m594("{n}")'
ed(m,
('                op.body_lo = op.body_lo.min(body_lo);',f'                if !{q("body_lo")} {{ op.body_lo = op.body_lo.min(body_lo); }}'),
('                op.body_hi = op.body_hi.max(body_hi);',f'                if !{q("body_hi")} {{ op.body_hi = op.body_hi.max(body_hi); }}'),
('                op.close_offset = op.close_offset.max(cand.close_offset);',f'                if !{q("close")} {{ op.close_offset = op.close_offset.max(cand.close_offset); }}'),
('= if whole_macro_invocation {',f'= if whole_macro_invocation && !{q("arg_range")} {{'),
('(open_offset.min(brace_lo), close_offset.max(brace_hi))',f'(if {q("arg_open")} {{ open_offset }} else {{ open_offset.min(brace_lo) }}, if {q("arg_close")} {{ close_offset }} else {{ close_offset.max(brace_hi) }})'),
('    role.open = open_offset;\n    let Some(file_path)',f'    if !{q("role_open")} {{ role.open = open_offset; }}\n    let Some(file_path)'),
('.filter(|_| ext.full.lo.is_macro())',f'.filter(|_| (ext.full.lo.is_macro() || {q("any_decl")}) && !{q("by_span")})'),
('c.incl == entry_key && c.body_lo <= mlo && mhi <= c.body_hi',f'(c.incl == entry_key || {q("any_incl")}) && ((c.body_lo <= mlo && mhi <= c.body_hi) || {q("any_body")})'))
ed(b,('            row.offset = open;\n',f'            if !{q("body_row")} {{ row.offset = open; }}\n'))
ed(o,('            let lo = opens.get(&def.decl).copied().unwrap_or(lo);',f'            let lo = if {q("kind36")} {{ lo }} else {{ opens.get(&def.decl).copied().unwrap_or(lo) }};'))
s=open(W+'mod.rs').read(); open(W+'mod.rs','w').write(s+'\nfn m594(n: &str) -> bool {\n    std::env::var("M594").is_ok_and(|v| v == n)\n}\n')
