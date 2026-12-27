import re
p='relocate_render.rs'; s=open(p).read()
def doc(fn,new,newname=None):
    """replace the /// block (up to #[test]) of fn"""
    global s
    i=s.index(f'#[test]\nfn {fn}('); j=i
    ls=s[:i].split('\n'); ls.pop()
    while ls and ls[-1].startswith('///'): ls.pop()
    head='\n'.join(ls)+'\n'
    body=s[i:]
    if newname: body=body.replace(f'fn {fn}(',f'fn {newname}(',1)
    s=head+''.join('/// '+l+'\n' if l else '///\n' for l in new.strip('\n').split('\n'))+body
def sub(a,b,n=1):
    global s
    assert s.count(a)==n,(a,s.count(a)); s=s.replace(a,b)
doc('render_wp232_collision_udir_split_blocks','''
WP-574 (`spec/migrate.md` §4.4; port of review probe `zz232_collision_udir_split_blocks`):
two textually identical `using namespace ::ext;` in two `namespace legacy` blocks, one
staying, one moving. The unit id cannot tell the copies apart, so they are tied: the
moving one stays too, and `M`'s use of `E` is requalified.''')
doc('render_wp232_collision_static_assert_split_blocks','''
WP-574 (`spec/migrate.md` §4.4; port of review probe
`zz232_collision_static_assert_split_blocks`): identical `static_assert`s in a staying and
a moving block. No name finds either, so each goes with its own block. The image is
right; verify counts the moved copy against the kept one: pinned `one_key_two_sides`.''')
doc('render_wp232_collision_macro_udir_mixed','''
WP-232 (port of review probe `zz232_collision_macro_udir_mixed`): a macro writes the
same `using namespace ::ext;` twice inside one `Mixed` block, once with a stayer
(`MM(S)`) and once with a mover (`MM(T)`), beside an unrelated mover. The staying
`MM(S)` is macro-written, in no run (WP-300): rule H-F refuses the root in round 1,
pinning `T` and `moved_fn` with it, so both copies stay and nothing is tied.''')
doc('render_wp232_collision_asm_split_blocks','''
WP-574 (`spec/migrate.md` §4.4): the same file-scope `asm("")` twice, inside
`extern "C++" { ... }` in a staying (`S`) and a moving (`M`) block, beside an unrelated
moving block. Each copy goes with its own block (pinned `one_key_two_sides`).''')

doc('render_wp232_km2_collision_direct_asm_split_blocks','''
Direct-member sibling of `render_wp232_collision_asm_split_blocks` (Kiln request
KM2, `docs/requests/KM2-file-scope-asm-extent.md`): since Kiln WP-4000 (#1075,
`9ba2e8364`) a direct `asm` has its declaration extent and so its unit.''')
doc('render_wp232_collision_consteval_split_blocks','''
WP-574 (`spec/migrate.md` §4.4): the same C++26 `consteval { ... }` block twice, in a
staying (`S`) and a moving (`M`) block beside an unrelated moving block, under
`-std=c++26`. Each copy goes with its own block (pinned `one_key_two_sides`).''')
doc('render_wp232_collision_three_copies_two_one_split','''
WP-574 (`spec/migrate.md` §4.4): three identical `using namespace ::ext;` copies across
3 blocks (`S1`, `S2`, `M`), under a 2/1 split (`S1`, `S2` stay) and a 1/2 split (`S1`
stays), beside an unrelated moving sibling. One group either way, which names the first
staying copy and every copy it holds.''')
doc('render_wp232_collision_cross_file_and_empty_block','''
WP-574 (`spec/migrate.md` §4.4): one `static_assert` in two files goes with each file's
own block, and a tie also holds a copy whose block holds nothing else.''')
sub("    // 4a. Cross-file collision between `a.h` and `b.h`.","    // 4a. One `static_assert` in `a.h` (staying) and `b.h` (moving).")
sub('''    // 4b. Empty-mover colliding block (`namespace legacy { using namespace ::ext; }`):
    //     fix round 1 kept it whole; a directive's side is not the fold's to change.
''','''    // 4b. A moving block that holds only a copy of the staying block's directive.
''')
sub('''// (DU) "a collision path changes a using-directive's side" (design 232r §5.5, the
// fallback: every content-key collision, of any kind, is `FoldError::ContentKeySplit`).''','''// (DU) "a using-directive goes to another side than its users" (WP-574: the copies of
// one directive are tied, and every other content-keyed unit goes by its place).''')
sub("// --- Content-key collisions (class DU, design 232r §5.5: every collision fails the fold)","// --- One content key on two sides (class DU, `spec/migrate.md` §4.4)")
doc('three_files','''
Review 232b Q2a: one directive in three files, one copy staying, two moving: the tie
holds both moving copies, in file order.''')
doc('mix','''
Review 232b Q2b: a `static_assert`, an `asm` (in `extern "C++"`) and a directive, each
copied across a staying and a moving block. Only the directive's copies are tied; the
others go with their own blocks (pinned `one_key_two_sides`).''')

doc('over_refusal','''
Review 232b Q2 N (over-refusal): a large moving block holding the directive of a
staying block. The tie holds the directive alone: `M`, `N` and `f` still move.''')
doc('empty_root_kept','''
Review 232b Q2: a staying copy and a directive-only block. The tie holds the
directive-only block, so `acme` has no directive and `M`'s use of `E` is requalified.''')
doc('render_wp232r_collision_static_assert_root_with_directive','''
WP-574 (`spec/migrate.md` §4.4): one `static_assert` in a staying and a moving root,
where the moving root also holds a using-directive of its own key. Each copy goes with
its root, and the directive moves with `M` (pinned `one_key_two_sides`).''')
doc('render_wp232r_var_directive_only_nested_opening','''
Class DU variant: a directive-only nested opening in the moving root, its copy in a
staying root: the tie holds it there.''')
doc('render_wp232r_var_directive_two_files_macro_copy','''
Class DU variant: one directive in two files, the moving copy written by a macro
defined in a third header.''')
doc('render_wp232r_var_static_assert_root_with_nested_directive','''
Class DU variant: one `static_assert` in a staying and a moving root, where the moving
root holds a using-directive in a NESTED opening only.''')
doc('render_wp232r_var_static_assert_staying_root_with_directive_errors','''
Class DU control: one `static_assert` in two roots, where the STAYING root holds a
directive and the moving root holds none.''','render_wp232r_var_static_assert_staying_root_with_directive')
sub('''/// `local_unit_key(key, file)` with its own file: two units, no collision, no Rule C
/// error; `S` and its copy stay,''','''/// `local_unit_key(key, file)` with its own file: two units, no tie; `S` and its copy stay,''')
sub('''/// block. One unit id (`local_unit_key(key, x.h)`), so a collision of a directive: Rule
/// C fails the fold, naming both copies.''','''/// block. One unit id (`local_unit_key(key, x.h)`), so the copies are tied.''')
sub('''// ::ext;`, and `k`'s `h(1)` changed from `ext::h(int)` (1) to `::h(long)` (2). Every
// collision now fails the fold, so no pin is made at all.''','''// ::ext;`, and `k`'s `h(1)` changed from `ext::h(int)` (1) to `::h(long)` (2). No pin
// is made for a `static_assert` (WP-574), so none spreads.''')
doc('render_wp232r_du_cross_root_control_no_directive','''
Review 232c's control for WA 1: the same shape with no directive anywhere. Nothing
stays but `S` and its `static_assert`; the other copy moves with `M`'s declaration.''')
sub('''/// 1's staying copy; before WP-243 Pass 5b failed the fold there, in a round whose plan
/// is never applied. Pass 5b now reads collisions only in a round with no refusal: after
/// the pin the whole block stays, nothing collides, and the image compiles and verifies.''','''/// 1's staying copy, in a round whose plan is never applied. After the pin the whole
/// block stays with both copies, and the image compiles and verifies.''')
doc('render_wp243_true_collision_after_refusal_errors','''
WP-243 variant 3 (review 232d's `zz232d_round2_true_collision`): round 1 refuses
`macro_body` at `SM`; in round 2, the first with no refusal, `SM`'s copy of the
`static_assert` stays and block 3's moves with `k` (pinned `one_key_two_sides`).''','render_wp243_split_after_refusal')
doc('render_wp243_true_collision_beside_refusal_errors_in_next_round','''
WP-243 variant 3b, a split already in round 1 beside a refusal elsewhere: block 2 (`S`,
staying) and block 4 (moving) hold one `static_assert`, while `SM` refuses
`macro_body`. Round 2, refusal-free, leaves each copy with its block.''','render_wp243_split_beside_refusal')
doc('render_wp243_both_copies_in_refused_block_true_collision','''
Review 243 MF-1, variant A: two copies of one `static_assert` sit in a refused block
(`pq.inc`'s included mixed opening refuses `include_split`), a third in a moving block
of `x.h`. Round 2 keeps the included block whole and moves the third copy with `k2`.''','render_wp243_both_copies_in_refused_block_split')
doc('render_wp243_two_tus_true_collision_one_refuses','''
Review 243 MF-1, variant B: a split across two TUs, only one TU's file refusing. `x.h`
(TU `m.cpp`) holds a copy beside the staying `S`; `y.h` (TU `n.cpp`) refuses
`macro_body` at `SM` and holds a moving copy in a separate, unrefused block. No reader
sees both copies, but the plan keeps the key: `n.cpp`'s is pinned `one_key_two_sides`.''','render_wp243_two_tus_split_one_refuses')
doc('known_limit_wp232_included_unnamed_only_opening_self_collision','''
Check d N-2: ONE `static_assert`, recorded twice by the extract, at the include span in
the includer (staying) and in `in.inc`'s own opening, which has no stayer and so reads
`AllMovers`. Its text stays where it is (before WP-574 the fold failed, on a collision
of the unit with itself).''','render_wp232_included_unnamed_only_opening')
doc('known_limit_wp232_included_unnamed_only_opening_self_collision_directive','''
The directive form of the case above (`namespace inner { using namespace ::ext; }`):
the one directive is tied to itself, and stays.''','render_wp232_included_unnamed_only_opening_directive')
sub("(WP-243; before it, a `content_key_split` read in the refused round 2).","(WP-243).")
sub('''    //    `M(B);` (pinning `B`): both refused rounds apply nothing. Before WP-243, Pass 5b
    //    read round 2's provisional sides (`M(A);`'s copy staying, `M(B);`'s in a refused
    //    span) and failed `content_key_split`, check d N-1's class; fix round 1 of WP-232
    //    pinned `B` by the collision instead, which design 232r §5.5 retired. Read in the
    //    refusal-free round 3, both copies stay and nothing collides.''','''    //    `M(B);` (pinning `B`): both refused rounds apply nothing. In the refusal-free
    //    round 3 both copies stay and nothing is tied.''')
sub("// --- WP-243: Pass 5b reads collisions only in a round with no refusal (check d N-1's","// --- WP-243: Pass 5b reads split keys only in a round with no refusal (check d N-1's")
open(p,'w').write(s)
p='relocate_requalify.rs'; s=open(p).read()
sub('''target in one namespace on two sides are one content key, which the fold
/// refuses (`ContentKeySplit`);''','''target in one namespace on two sides are one content key, whose copies the
/// fold ties (WP-574: both stay);''')
open(p,'w').write(s)
