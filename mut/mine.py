import sys
R='crates/slip_digest/src/reach.rs'
O='crates/slip_digest/src/operands.rs'
W='crates/slip_digest/src/walk.rs'
M={
 'Y1-site9-anyunit-at-loc': (R, """            cur = ast.decls.lexical_ctx(d);
        }
        self.reach.site9_written(loc, None)""", """            cur = ast.decls.lexical_ctx(d);
        }
        self.reach.site9.iter().any(|&(l, _)| l == loc)"""),
 'Y2-site9-no-order': (R, """            cur = ast.decls.lexical_ctx(d);
        }
        self.reach.site9_written(loc, None)""", """            cur = ast.decls.lexical_ctx(d);
        }
        false"""),
 'Y3-site9-no-chain': (R, """            cur = ast.decls.lexical_ctx(d);
        }
        self.reach.site9_written(loc, None)""", """            cur = None; let _ = ast.decls.lexical_ctx(d);
        }
        self.reach.site9_written(loc, None)"""),
 'Y4-site9-no-qualified': (O, """    if qlo != lo {
        w.record_site9(qlo, unit);
    }""", ""),
 'Y5-site9-ignore-dropped': (W, """            && self.dropped == 0
            && let Some(r) = self.reach.as_mut()
        {
            r.mark_site9(lo, unit);""", """            && let Some(r) = self.reach.as_mut()
        {
            r.mark_site9(lo, unit);"""),
 'Y6-fold-key-collapsed': (R, "f.file == file && f.lo <= off", "f.lo <= off"),
 'Y7-locate-no-include-fallback': (R, """        for _ in 0..8 {
            if let Some((base, off)) = inclusion_pos(sm, cur)""", """        for _ in 0..1 {
            if let Some((base, off)) = inclusion_pos(sm, cur)"""),
 'Y8-macro-rows-unchecked': (R, """            if let Some(rows) = self.by_macro.get(&info.base)
                && pick_tightest(rows, cur.to_raw()).is_some()
            {""", """            if let Some(rows) = self.by_macro.get(&info.base)
            {"""),
}
k=sys.argv[1]
f,a,b=M[k]
s=open(f).read()
assert s.count(a)==1, (k, s.count(a))
open(f,'w').write(s.replace(a,b))
print(f)
