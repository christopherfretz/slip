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
 "M1-memo-always": (TY, """        let use_memo = self.head_depth_base.is_none();""", """        let use_memo = true;"""),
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
id_ = sys.argv[1]
f, old, new = M[id_]
p = W + f
src = open(p).read()
n = src.count(old)
if n != 1:
    sys.exit(f"{id_}: old string found {n} times in {f}")
open(p, "w").write(src.replace(old, new))
print("applied", id_, "to", f)
