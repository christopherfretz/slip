import sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b/crates/slip_digest/src/"
OS = "own_spelling.rs"; TE = "templ.rs"; TY = "types.rs"; RF = "refs.rs"; EP = "expr_profile.rs"
M = {
 # second review's
 "B2": (OS, """                && ast.decls.get(t).kind() == DeclKind::ClassTemplate
                && let Some(info) = ast.template_info(t)""",
            """                && ast.decls.get(t).kind() == DeclKind::ClassTemplate
                && ast.decls.get(t).ctx().is_some_and(|c| ast.decls.get(c).kind() == DeclKind::Namespace)
                && let Some(info) = ast.template_info(t)"""),
 "R2": (OS, """            .bit(flags.contains(FriendFormFlags::EVERY_SPEC))
""", """            .bit(false)
"""),
 "R3": (OS, """            .bit(flags.contains(FriendFormFlags::DEPENDENT)),
""", """            .bit(false),
"""),
 # WA1b re-aimed: the class template head's requires-clause in a friend key-form head is dropped
 "WA1b": (TE, """            Head::Key => crate::expr_dep::profile_expr(w, s, r),""",
              """            Head::Key if w.head_depth_base.is_some() => {}
            Head::Key => crate::expr_dep::profile_expr(w, s, r),"""),
 # neon's
 "MF-nested-key-mode": (TE, """        if w.in_key > 0 || w.head_key_mode > 0 {""", """        if w.in_key > 0 {"""),
 "MF-relative-depth": (TE, """    match w.head_depth_base {
        None => {""", """    match None::<u32> {
        None => {"""),
 "SF1": (OS, """        if flags.contains(FriendFormFlags::EVERY_SPEC) {
            s.indeterminate(Cause::Unaccounted("FriendFormFlags/every-spec-resolved"));
        }""", ""),
 "SF2": (OS, """    if kind == FriendFormKind::Class && requires.is_some() {
        s.indeterminate(Cause::Unaccounted("FriendForm/class-requires"));
    }""", ""),
 # mine
 "M1-memo-always": (TY, """        let use_memo = self.head_depth_base.is_none()
            || !self.ast.types.flags(c.ty()).intersects(TypeFlags::DEPENDENT_INSTANTIATION);""", """        let use_memo = true;"""),
 "M2-no-outer-flag": (TE, """            if let Some(rel) = depth.checked_sub(base) {
                s.bool(true).uv(u64::from(rel));
            } else {
                s.bool(false).uv(u64::from(depth));
            }""", """            if let Some(rel) = depth.checked_sub(base) {
                s.uv(u64::from(rel));
            } else {
                s.uv(u64::from(depth));
            }"""),
 "M3-refs-raw": (RF, """                    crate::templ::write_head_depth(self, s, u32::from(p.depth));""",
                     """                    s.uv(u64::from(p.depth));"""),
 "M4-profile-raw": (EP, """                s.uv(D_TEMPLATE_PARM);
                crate::templ::write_head_depth(w, s, u32::from(depth));""", """                s.uv(D_TEMPLATE_PARM);
                s.uv(u64::from(depth));"""),
 "M4b-nttp-profile-raw": (EP, """                s.uv(D_NTTP);
                crate::templ::write_head_depth(w, s, u32::from(depth));""", """                s.uv(D_NTTP);
                s.uv(u64::from(depth));"""),
 "M5-canon-ttp-raw": (TY, """                crate::templ::write_head_depth(self, s, depth);
                s.uv(u64::from(index)).bool(pack);
            }
            TemplateName::SubstTemplateTemplateParm""", """                s.uv(u64::from(depth));
                s.uv(u64::from(index)).bool(pack);
            }
            TemplateName::SubstTemplateTemplateParm"""),
 "M6-base-zero": (OS, """    w.head_depth_base = head_list.first().map(|&h| u32::from(w.ast.templates.param_list(h).depth));""",
                      """    w.head_depth_base = head_list.first().map(|_| 0);"""),
}

LG = "operands/ledger.rs"; OP = "operands.rs"
M.update({
 # fix round 3: one per ruling
 "FR3-MF1a-no-redecl": (LG, """fn redeclaring_friend(ast: &Ast, d: DeclId) -> Option<DeclId> {
""", """fn redeclaring_friend(ast: &Ast, d: DeclId) -> Option<DeclId> {
    if true { return None; }
"""),
 "FR3-MF1a-no-spans": (LG, """    let mut out = Vec::new();
    for m in ast.members(r) {""", """    let mut out = Vec::new();
    if true { return out; }
    for m in ast.members(r) {"""),
 "FR3-MF1a-raw-loc": (LG, """        let at = sm.expansion_loc(lo);""", """        let at = lo;"""),
 "FR3-MF1b-no-claims": (OS, """    w.head_claims = crate::operands::collecting(w);""", """    w.head_claims = false;"""),
 "FR3-MF1b-no-mark": (EP, """    crate::operands::mark_in_head(w, e);
""", ""),
 "FR3-SF1-bypass-all": (TY, """        let use_memo = self.head_depth_base.is_none()
            || !self.ast.types.flags(c.ty()).intersects(TypeFlags::DEPENDENT_INSTANTIATION);""", """        let use_memo = self.head_depth_base.is_none();"""),
})

M.update({
 # this re-check's (Q1-Q2)
 "D1-at-least-one": (LG, """        match (found.next(), found.next()) {
            (Some(&(_, _, f)), None) => Some(f),
            _ => None,
        }""", """        found.next().map(|&(_, _, f)| f)"""),
 "D2-spelling-loc": (LG, """        let at = sm.expansion_loc(lo);""", """        let at = sm.spelling_loc(lo);"""),
 "D2b-spelling-spans": (LG, """        let lo = sm.expansion_loc(ast.templates.param_list(first).template_loc);
        let hi = sm.expansion_span(form.name_loc).hi;""", """        let lo = sm.spelling_loc(ast.templates.param_list(first).template_loc);
        let hi = sm.spelling_loc(form.name_loc);"""),
 "D3-bypass-dependent-only": (TY, """            || !self.ast.types.flags(c.ty()).intersects(TypeFlags::DEPENDENT_INSTANTIATION);""",
                                  """            || !self.ast.types.flags(c.ty()).contains(TypeFlags::DEPENDENT);"""),
 "D4-mark-in-types": (OP, """    if w.head_claims && w.in_key == 0 && w.type_nesting == 0 {""", """    if w.head_claims {"""),
 "D5-spans-dependent-rows": (LG, """        if form.kind != FriendFormKind::Class || form.flags.contains(FriendFormFlags::DEPENDENT) {""",
                                 """        if form.kind != FriendFormKind::Class {"""),
 "D6-redecl-any-form": (LG, """            && matches!(ast.friend_form(m), FriendFormAnswer::None)
    })""", """    })"""),
})

M.update({
 "DBG-friend": (OS, """pub(crate) fn friend_name(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, target: FriendTarget) {
    let ast = w.ast;
""", """pub(crate) fn friend_name(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, target: FriendTarget) {
    let ast = w.ast;
    {
        let tk = match target { FriendTarget::Decl(t) => format!("Decl {:?} kind={:?} ctx={:?} lex={:?}", t, ast.decls.get(t).kind(), ast.decls.get(t).ctx(), ast.decls.lexical_ctx(t)), _ => "Type".to_string() };
        let fa = match ast.friend_form(d) { FriendFormAnswer::None => "None".to_string(), FriendFormAnswer::NotCarried => "NotCarried".to_string(), FriendFormAnswer::Row(v) => format!("Row kind={:?} flags={:?} entity={:?}", v.form().kind, v.form().flags, v.form().entity) };
        eprintln!("ZZDBG friend_name d={:?} unit_level={} in_key={} target={} form={}", d, w.unit_level(), w.in_key, tk, fa);
    }
"""),
})

M.update({
 "DBG2": (OS, """    w.head_depth_base = head_list.first().map(|&h| u32::from(w.ast.templates.param_list(h).depth));
    w.head_key_mode += 1;""", """    w.head_depth_base = head_list.first().map(|&h| u32::from(w.ast.templates.param_list(h).depth));
    for &h in head_list {
        let l = w.ast.templates.param_list(h);
        let ps: Vec<String> = w.ast.lists.iter::<DeclId>(l.params).map(|p| format!("{:?} kind={:?} ty={:?}", p, w.ast.decls.get(p).kind(), w.ast.decls.get(p).ty().map(|q| w.ast.types.canonical(q)))).collect();
        eprintln!("ZZDBG2 heads depth={} base={:?} unit={:?} params={:?}", l.depth, w.head_depth_base, w.unit_level(), ps);
    }
    w.head_key_mode += 1;"""),
})
id_ = sys.argv[1]
f, old, new = M[id_]
p = W + f
src = open(p).read()
n = src.count(old)
if n != 1:
    sys.exit(f"{id_}: old string found {n} times in {f}")
open(p, "w").write(src.replace(old, new))
print("applied", id_, "to", f)
