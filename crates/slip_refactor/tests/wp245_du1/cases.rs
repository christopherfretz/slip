//! WP-245 (DU-1, design 232r §3.4): the variant probes of the package's bug class ("a
//! decision read from the innermost directive when an outer link of the path split"), as
//! permanent tests. Each render case converges, renders with the reference render (which
//! applies `directive_keep` to every unmarked name found through a using-directive path),
//! compiles the pre and post images with clang 19 and runs `slip verify`.

use super::*;

use slip_refactor::relocate::directives::DirectiveKeep;

/// The render's DU-1 decisions in `rel`, as `(name text, "Keep" | "R4 <text>" | "R3 <text>"
/// | "Split" | "path_fail_closed")` in source order.
pub(super) fn du_of(done: &Done, rel: &str) -> Vec<(String, String)> {
    let (_, pre, marks) = done.fx.sources.iter().find(|(r, _, _)| r == rel).expect("source");
    let mut ds = du1::decisions(done, &done.fx.path(rel), marks);
    ds.sort_by_key(|d| (d.row.first, d.row.hi));
    ds.into_iter()
        .map(|d| {
            let name = if d.row.writable {
                pre[d.row.first..d.row.hi].to_owned()
            } else {
                format!("<macro {}>", d.row.referent)
            };
            let what = match (d.keep, d.text) {
                (DirectiveKeep::Keep, _) => "Keep".to_owned(),
                (DirectiveKeep::Split, _) => "Split".to_owned(),
                (DirectiveKeep::FailClosed, _) => "path_fail_closed".to_owned(),
                (DirectiveKeep::R4, Some(t)) => format!("R4 {t}"),
                (DirectiveKeep::R3, Some(t)) => format!("R3 {t}"),
                (k, None) => format!("{k:?} (no text)"),
            };
            (name, what)
        })
        .collect()
}

/// Asserts the render's DU-1 decisions in `rel`.
pub(super) fn assert_du(done: &Done, rel: &str, want: &[(&str, &str)]) {
    let got = du_of(done, rel);
    let want: Vec<(String, String)> =
        want.iter().map(|&(a, b)| (a.to_owned(), b.to_owned())).collect();
    assert_eq!(got, want, "DU-1 decisions in {rel}\n{}", done.summary());
}

/// The N-3 frame: `ext::E` and `ext::h(int)` outside the root, `::h(long)` at global scope,
/// and a `Mixed` root whose nested `in` keeps `S` (policy `stay legacy::in::S`) while `M`
/// and `N` move. `{pre}` goes before `legacy`, `{lib}` into `legacy` before `in`, `{dirs}`
/// into `in` before `S`, and `{body}` into `S`.
fn frame(pre: &str, lib: &str, dirs: &str, body: &str) -> String {
    format!(
        "#pragma once\n\
         namespace ext {{ struct E {{ int e; }}; constexpr int h(int) {{ return 1; }} \
         inline constexpr int ev = 7; namespace deep {{ struct Q {{ int q; }}; }} }}\n\
         constexpr int h(long) {{ return 2; }}\n\
         {pre}\n\
         namespace legacy {{\n\
         struct M {{ int m; }};\n\
         {lib}\n\
         namespace in {{ {dirs} struct S {{ {body} int s; }}; }}\n\
         struct N {{ int n; }};\n\
         }}\n"
    )
}

/// `m.cpp` for [`frame`]: uses `M`, `S` and `N` (marked), and `extra`.
fn frame_main(extra: &str) -> String {
    format!(
        "#include \"x.h\"\n{extra}\n\
         int use() {{ return $(legacy::M){{1}}.m + $(legacy::in::S){{}}.s + $(legacy::N){{3}}.n; }}\n"
    )
}

const STAY_S: &str = "stay legacy::in::S\n";
// An independent mover keeps `in` split even when W1 can carry a whole staying child.
const MIXED_EXT_DIRECTIVE: &str = "using namespace ::ext; struct InMover {};";

/// Runs a [`frame`] case whose lookup is held (kind 7): the hold pins `in`'s
/// content-keyed directive (`unkeyed_unit`), the root refuses `stay_not_honoured` and is
/// kept whole (WP-252 H-F), so nothing splits and DU-1 keeps the name. The image compiles
/// with clang 19 and verifies.
fn held_run(tag: &str, x: &str, extra: &str) -> Done {
    let m = frame_main(extra);
    let r = run(tag, &[("x.h", x), ("m.cpp", &m)], &one("m.cpp"), STAY_S);
    assert!(hf_kept_whole(&r, "x.h"), "{tag}: {}", r.summary());
    assert!(r.stays("legacy::M") && r.stays("legacy::N"), "{tag}: {}", r.summary());
    r
}

/// Runs a [`frame`] case: converge, render, clang 19 pre and post, `slip verify`.
fn frame_run(tag: &str, x: &str, extra: &str, policy: &str) -> Done {
    let m = frame_main(extra);
    let r = run(tag, &[("x.h", x), ("m.cpp", &m)], &one("m.cpp"), policy);
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::M"), "{tag}: {}", r.summary());
    r
}

/// Probe "a type" (N-3 b4): `E*` in the staying `S`, found through `in`'s moving
/// directive: R4.
#[test]
fn render_wp245_type() {
    let x = frame("", "", MIXED_EXT_DIRECTIVE, "E* p = nullptr;");
    let r = frame_run("wp245_type", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
    assert!(post_of(&r, "x.h").contains("::ext::E* p"), "{}", post_of(&r, "x.h"));
}

/// Probe "a variable": `ev` in a member function of the staying `S`: R4.
#[test]
fn render_wp245_variable() {
    let x = frame("", "", MIXED_EXT_DIRECTIVE, "static constexpr int f() { return ev; }");
    let r = frame_run("wp245_variable", &x, "static_assert(legacy::in::S::f() == 7);", STAY_S);
    assert_du(&r, "x.h", &[("ev", "R4 ::ext::ev")]);
}

/// Probe "a call" (the silent b5 shape): `h(1)` found through `in`'s directive
/// (`ext::h(int)`, 1); left as written in the staying `S` after the directive moved, it
/// would find `::h(long)` (2) and the `static_assert` would fail. Verdict: held (kind 7
/// `ord_udir`), the root kept whole ([`held_run`]); DU-1 keeps `h`.
#[test]
fn render_wp245_call_b5_shape() {
    let x = frame("", "", "using namespace ::ext;", "static constexpr int f() { return h(1); }");
    let r = held_run("wp245_call", &x, "static_assert(legacy::in::S::f() == 1);");
    assert_du(&r, "x.h", &[("h", "Keep")]);
}

/// Probe "a namespace name" (the U1 "expected namespace name" shape): `deep` in
/// `deep::Q` names `ext::deep` through `in`'s moving directive: R4 writes `::ext::deep`.
#[test]
fn render_wp245_namespace_name() {
    let x = frame("", "", MIXED_EXT_DIRECTIVE, "deep::Q q{};");
    let r = frame_run("wp245_namespace_name", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("deep", "R4 ::ext::deep")]);
}

/// Probe "a chain of 2, the outer link split" (kills M1, reading only the innermost
/// link): `using namespace ::hub;` in `in` moves, `hub`'s `using namespace ::ext;` is
/// above the root. The innermost link alone keeps `E`, and `S` would lose it.
#[test]
fn render_wp245_chain_outer_split() {
    let x = frame(
        "namespace hub { using namespace ::ext; }",
        "",
        "using namespace ::hub; struct InMover {};",
        "E x{};",
    );
    let r = frame_run("wp245_chain_outer", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Probe "a chain of 2, the inner link split" (kills M2, deciding the sides from the
/// entry directive alone): the entry is a block-scope directive in the staying `S`, its
/// nominee `lib` moves with the inner directive. Every link under the root must end on
/// the use's side (232r §3.4): R4.
#[test]
fn render_wp245_transitive_inner_split() {
    let x = frame(
        "",
        "namespace lib { struct L { int l; }; using namespace ::ext; }",
        "",
        "static int f() { using namespace $(::legacy::lib|~x.h:struct L:legacy::lib); \
         return E{3}.e; }",
    );
    let r = frame_run("wp245_inner_split", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Probe "a chain of 3, the entry moves": `in`'s `using namespace ::hub2;` moves,
/// `hub2` and `hub` are above the root: R4.
#[test]
fn render_wp245_chain_of_three_entry_moves() {
    let x = frame(
        "namespace hub { using namespace ::ext; } namespace hub2 { using namespace ::hub; }",
        "",
        "using namespace ::hub2; struct InMover {};",
        "E x{};",
    );
    let r = frame_run("wp245_chain3_entry", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Probe "a chain of 3, the middle link moves": the entry is a block-scope directive in
/// the staying `S`, `lib2`'s `using namespace ::hub;` moves with `lib2`, `hub` is above
/// the root: R4.
#[test]
fn render_wp245_chain_of_three_middle_moves() {
    let x = frame(
        "namespace hub { using namespace ::ext; }",
        "namespace lib2 { struct L2 { int l; }; using namespace ::hub; }",
        "",
        "static int f() { using namespace $(::legacy::lib2|~x.h:struct L2:legacy::lib2); \
         return E{3}.e; }",
    );
    let r = frame_run("wp245_chain3_middle", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Probes "a block-scope directive" and "a chain of 3, every link on the use's side": the
/// entry is a block-scope directive in the staying `S`, `hub2` and `hub` above the root.
/// Kept as written, and the image compiles and verifies.
#[test]
fn render_wp245_block_scope_chain_of_three_kept() {
    let x = frame(
        "namespace hub { using namespace ::ext; } namespace hub2 { using namespace ::hub; }",
        "",
        "",
        "static int f() { using namespace ::hub2; return E{3}.e; }",
    );
    let r = frame_run("wp245_chain3_kept", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "Keep")]);
}

/// Probe "a qualified [namespace.qual]/2 lookup whose scope holds the directive" (R3):
/// `q::E` in the staying `S` finds `E` through `q`'s directive, which moves while `q::Z`
/// stays. R3 writes the whole name from the global namespace.
#[test]
fn render_wp245_qualified_r3() {
    let x = frame(
        "",
        "namespace q { using namespace ::ext; struct Z { int z; }; struct QMover {}; }",
        "",
        "q::E x{};",
    );
    let r = frame_run(
        "wp245_qualified_r3",
        &x,
        "int z() { return $(legacy::q::Z){5}.z; }",
        "stay legacy::in::S\nstay legacy::q::Z\n",
    );
    assert_du(&r, "x.h", &[("q::E", "R3 ::ext::E")]);
}

/// Probe "a macro-written directive": `UD` writes `in`'s directive; it is placed at its
/// expansion (it moves), `S`'s `E` is requalified.
#[test]
fn render_wp245_macro_written_directive() {
    let x = frame("#define UD using namespace ::ext;", "", "UD", "E x{};");
    let r = frame_run("wp245_macro_dir", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Probe "a macro-written user": `FIELD` writes `S`'s `E x;` in a macro body, which cannot
/// be requalified per use: `Split` (`operator_split`, a refusal). The post image the
/// render leaves does not compile, which is why it is a refusal.
#[test]
fn render_wp245_macro_written_user_splits() {
    let x = frame("#define FIELD ::ext::E y{}; E x{};", "", MIXED_EXT_DIRECTIVE, "FIELD");
    let m = frame_main("");
    let r = converge("wp245_macro_user", &[("x.h", &x), ("m.cpp", &m)], &one("m.cpp"), STAY_S);
    assert_du(&r, "x.h", &[("<macro ext::E>", "Split")]);
}

/// Probe "spec rows": the dependent `h(t)` in a member template of the staying `S` has no
/// main-table path; its specialisation's row has the path through `in`'s directive (the
/// render reads it: one row). Verdict: held, kept whole ([`held_run`]); DU-1 keeps `h`.
#[test]
fn render_wp245_spec_row() {
    let x = frame(
        "",
        "",
        "using namespace ::ext;",
        "template <class T> static constexpr int g(T t) { return h(t); }",
    );
    let r = held_run("wp245_spec_row", &x, "static_assert(legacy::in::S::g(1) == 1);");
    assert_du(&r, "x.h", &[("h", "Keep")]);
}

/// Probe "an operator found through a path" (`written_ops`): `a + a` in the staying `S`
/// finds `ext::operator+` only through `in`'s directive (ADL looks in `ext2`). An operator
/// has no qualifier to write (were it split, `Split`: `directives::tests::outcomes`).
/// Verdict: held (kind 7), kept whole ([`held_run`]); DU-1 keeps `+`.
#[test]
fn render_wp245_operator_held() {
    let x = frame(
        "namespace ext2 { struct W { int w; }; } \
         namespace ext { inline int operator+(ext2::W, ext2::W) { return 5; } }",
        "",
        "using namespace ::ext;",
        "static int f() { ext2::W a{1}; return a + a; }",
    );
    let r = held_run("wp245_operator", &x, "");
    assert_du(&r, "x.h", &[("+", "Keep")]);
}

/// Probe "a `FailClosed` path" (kills M3, reading it as `Absent`): Kiln records no
/// unverified path in any shape Slip can write yet, so the row of `render_wp245_type` is
/// marked `FailClosed`: never kept, never requalified on its strength, refused with its
/// own cause `path_fail_closed` (review 245 SF-2; was reported as `operator_split`).
#[test]
fn render_wp245_failclosed_path_refused() {
    let x = frame("", "", "using namespace ::ext;", "E* p = nullptr;");
    let m = frame_main("");
    let mut r = converge("wp245_failclosed", &[("x.h", &x), ("m.cpp", &m)], &one("m.cpp"), STAY_S);
    let rows = std::mem::take(&mut r.fx.du.rows);
    r.fx.du.rows = rows.into_iter().map(|row| du1::UdirRow { fail_closed: true, ..row }).collect();
    assert_du(&r, "x.h", &[("E", "path_fail_closed")]);
    // A use on the same side as its directive is not kept either.
    let x2 = frame("", "", "", "").replace(
        "struct N { int n; };",
        "struct N { int n; }; namespace mv { using namespace ::ext; struct V { E v; }; }",
    );
    let mut r2 =
        converge("wp245_failclosed_2", &[("x.h", &x2), ("m.cpp", &m)], &one("m.cpp"), STAY_S);
    let rows = std::mem::take(&mut r2.fx.du.rows);
    r2.fx.du.rows = rows.into_iter().map(|row| du1::UdirRow { fail_closed: true, ..row }).collect();
    assert_du(&r2, "x.h", &[("E", "path_fail_closed")]);
}

/// Probe "two directives nominating the same namespace": `::ext` is nominated above the
/// root and in `in`. Kiln records the first verified path only; either path gives a right
/// image (the directive above the root still applies post-image; the moving one gives a
/// needless R4).
#[test]
fn render_wp245_two_directives_same_namespace() {
    let x = frame("using namespace ::ext;", "", "using namespace ::ext;", "E x{};");
    let r = frame_run("wp245_two_same", &x, "", STAY_S);
    let du = du_of(&r, "x.h");
    assert_eq!(du.len(), 1, "{du:?}");
    assert!(du[0].1 == "Keep" || du[0].1 == "R4 ::ext::E", "{du:?}");
}

/// Probe "an inline namespace with no directive": `ext::E2` and `::ext::v1::E2` (`v1`
/// inline) are found with no directive (`Absent`), so DU-1 has no row for them.
#[test]
fn render_wp245_inline_namespace_absent() {
    let x = frame(
        "namespace ext { inline namespace v1 { struct E2 { int e; }; } }",
        "",
        "",
        "ext::E2 j{}; ::ext::v1::E2 k{};",
    );
    let r = frame_run("wp245_inline_absent", &x, "", STAY_S);
    assert_du(&r, "x.h", &[]);
}

/// Probe "a directive above the rule root": `using namespace ::ext;` at global scope
/// applies whatever moves: kept.
#[test]
fn render_wp245_directive_above_root_kept() {
    let x = frame("using namespace ::ext;", "", "", "E x{};");
    let r = frame_run("wp245_above_root", &x, "", STAY_S);
    assert_du(&r, "x.h", &[("E", "Keep")]);
}

/// Probe "a capture(F) collision with the first identifier" (kills M4): `N` moves into
/// `acme` with its directive, but `acme` already declares `E`, which would capture `E`
/// at `N`: R4.
#[test]
fn render_wp245_capture_collision() {
    let x = frame("namespace acme { struct E { int z; }; }", "", "", "")
        .replace("struct N { int n; };", "using namespace ::ext; struct N { int n; E y{}; };");
    let r = frame_run("wp245_capture", &x, "int cap() { return $(legacy::N){}.y.e; }", STAY_S);
    assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Probe "the referent's post-image namespace is not the one Dn nominates" (kills M5):
/// `S::f`'s block-scope `using namespace ::legacy::lib;` stays and still nominates
/// `legacy::lib` (`L2` stays there), but `L` moved to `acme::lib`: R4.
#[test]
fn render_wp245_referent_moved_namespace() {
    let x = frame(
        "",
        "namespace lib { struct L { int l; }; struct L2 { int l2; }; }",
        "",
        "static int f() { using namespace ::legacy::lib; return L{4}.l; }",
    );
    let r = frame_run(
        "wp245_referent_moved",
        &x,
        "int l2() { return $(legacy::lib::L2){6}.l2; }",
        "stay legacy::in::S\nstay legacy::lib::L2\n",
    );
    assert_du(&r, "x.h", &[("L", "R4 ::acme::lib::L")]);
}

/// Probe "a friend found through a directive" (the package's possible gap: Kiln's friend
/// row carries the path, `slip_kiln` `wp245_directive_paths_on_every_row_kind`). `S`'s
/// `friend class X;` binds `in::ea::X` through `in`'s `using namespace ea;`, the nominee
/// inside the innermost enclosing namespace (Kiln WP-4009 `InnermostNamespaceSubtree`,
/// Kiln's `class.friend/class-key-nominee-run.cpp`). Clang 19 and Kiln bind it; gcc 14
/// does not (it introduces `in::X` and rejects the access). The divergence the WP names
/// for clang is the other shape, a directive above the innermost namespace
/// (`class-key-nominee-outer-directive-run.cpp`, no binding, so no path). So the proof
/// is clang 19's: the `static_assert` reads `S`'s private `z` through the friendship in
/// the pre and the post image. FT1 keeps `ea::X` with `S`, and R4 writes
/// `::legacy::in::ea::X`. The moved directive with the relative nominee changes
/// what it names, which verify rejects (WP-305). The anchored nominee keeps its
/// binding and the complete image verifies.
#[test]
fn render_wp245_friend_through_directive() {
    // The relative nominee sees a moving `ea` shell. The anchored control
    // splits `in` but keeps `ea` whole.
    for (tag, nominee, nested, sibling) in [
        ("wp245_friend", "ea", "struct EaMover {};", ""),
        ("wp304_friend_anchored", "::legacy::in::ea", "", "struct InMover {};"),
    ] {
        let x = frame(
            "",
            "",
            &format!(
                "namespace ea {{ struct X {{ template <class T> static constexpr int peek(const T& t) \
                 {{ return t.z; }} }}; {nested} }} using namespace {nominee}; {sibling}"
            ),
            "friend class X; private: int z = 4; public:",
        );
        let r = frame_run(
            tag,
            &x,
            "static_assert($(legacy::in::ea::X)::peek($(legacy::in::S){}) == 4);",
            STAY_S,
        );
        assert_eq!(r.reasons("legacy::in::ea::X"), [StayReason::S7Primary], "{}", r.summary());
        assert_du(&r, "x.h", &[("X", "R4 ::legacy::in::ea::X")]);
        let post = post_of(&r, "x.h");
        assert!(post.contains("friend class ::legacy::in::ea::X;"), "{post}");
    }
}
