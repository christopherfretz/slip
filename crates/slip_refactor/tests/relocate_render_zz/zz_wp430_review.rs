//! Review probes for the H-F span narrowing (WP-430): macro member edges,
//! enclosing directive spans and lookup through a retained using-directive.

use super::*;

/// No wrong image: either the engine leaves the tree unedited, or Clang
/// accepts the image and it exits as the pre image.
fn assert_safe(tag: &str, done: &Done) {
    let e = engine(done);
    if e.accepted && e.edited {
        assert_t1_verified(tag, done, &["a.cpp"]);
    } else {
        eprintln!("{tag}: engine refused {:?}", e.refusals);
    }
}

fn show(tag: &str, done: &Done) {
    eprintln!("{tag}: rounds {:?}\n{}\n{}", done.rounds, done.summary(), t1_images(done));
}

/// One invocation ends the first member and starts the second: a barrier
/// must remain, so the second member stays with the first.
#[test]
fn zz_wp430_macro_crossing_two_members_stays_atomic() {
    let source = "#define MID return 7; } int move_me() {\n\
        namespace legacy {\n\
        int hold() { MID return 3; }\n\
        int other() { return 1; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::other)() - 11; }\n";
    let tag = "zz-wp430-crossing";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    show(tag, &done);
    assert!(done.stays("legacy::move_me()"), "{}", done.summary());
    assert_t1_verified(tag, &done, &["a.cpp"]);
}

/// Two members written in one function-like invocation's argument.
#[test]
fn zz_wp430_two_members_in_one_argument_stay_atomic() {
    let source = "#define KEEP(x) x\n\
        namespace legacy {\n\
        KEEP(int hold() { return 7; } int move_me() { return 3; })\n\
        int other() { return 1; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::other)() - 11; }\n";
    let tag = "zz-wp430-one-argument";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    show(tag, &done);
    assert!(done.stays("legacy::move_me()"), "{}", done.summary());
    // The span holding both members is the invocation: `other` is outside it.
    assert!(!done.stays("legacy::other()"), "{}", done.summary());
    assert_t1_verified(tag, &done, &["a.cpp"]);
}

/// An empty object-like macro before a member whose type stays: Kiln's
/// caution (`ABI T` admits `legacy::` but not `::legacy::`).
#[test]
fn zz_wp430_object_like_invocation_before_a_staying_type() {
    let source = "#define ABI\n\
        namespace legacy {\n\
        struct Hold { int v = 7; };\n\
        ABI Hold make_it() { return {}; }\n\
        int other() { return 3; }\n\
        }\n\
        int main() { return $(legacy::make_it)().v + $(legacy::other)() - 10; }\n";
    let tag = "zz-wp430-abi-glue";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::Hold\n");
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
}

/// Conditional chains with comments around the directive lines.
#[test]
fn zz_wp430_conditional_envelope_with_comments() {
    for (name, open, close) in [
        ("leading-comment", "/* note */ #if 1", "#endif"),
        ("glued-comment", "/* note */#if 1", "#endif"),
        ("trailing-line-comment", "#if 1", "#endif // trailing"),
        ("trailing-block-comment", "#if 1", "#endif /* one\n two */"),
        ("indented", "   #if 1", "   #endif"),
        ("previous-line-comment", "// before\n#if 1", "#endif"),
    ] {
        let source = format!(
            "namespace legacy {{\n\
             int together() {{ return 2; }}\n\
             {open}\n\
             int hold() {{ return 7; }}\n\
             {close}\n\
             int move_me() {{ return 3; }}\n\
             }}\n\
             int main() {{ return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() - 12; }}\n"
        );
        let tag = format!("zz-wp430-cond-{name}");
        let done = converge(&tag, &[("a.cpp", &source)], &one("a.cpp"), "stay legacy::hold()\n");
        show(&tag, &done);
        assert_t1_verified(&tag, &done, &["a.cpp"]);
    }
}

/// CRLF line endings around a conditional envelope.
#[test]
fn zz_wp430_conditional_envelope_crlf() {
    let source = "namespace legacy {\r\n\
        int together() { return 2; }\r\n\
        #if 1\r\n\
        int hold() { return 7; }\r\n\
        #endif\r\n\
        int move_me() { return 3; }\r\n\
        }\r\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() - 12; }\r\n";
    let tag = "zz-wp430-cond-crlf";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
}

/// Nested chains: the stayer in the inner chain pins only the inner chain.
#[test]
fn zz_wp430_nested_conditional_pins_the_inner_chain() {
    let source = "namespace legacy {\n\
        #if 1\n\
        int outer_move() { return 1; }\n\
        #if 1\n\
        int hold() { return 7; }\n\
        int together() { return 2; }\n\
        #endif\n\
        int outer_move2() { return 1; }\n\
        #else\n\
        int skipped() { return 0; }\n\
        #endif\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() + $(legacy::outer_move)() + $(legacy::outer_move2)() - 14; }\n";
    let tag = "zz-wp430-nested-cond";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// A using-directive retained with a conditional envelope: a mover after
/// it must keep finding `detail::f`, not the global `f`.
#[test]
fn zz_wp430_retained_using_directive_in_conditional() {
    let source = "int f() { return 100; }\n\
        namespace legacy {\n\
        namespace detail { int f() { return 3; } }\n\
        int together() { return 2; }\n\
        #if 1\n\
        using namespace detail;\n\
        int hold() { return 7; }\n\
        #endif\n\
        int move_me() { return f(); }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() - 12; }\n";
    let tag = "zz-wp430-cond-udir";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
}

/// The same with the using-directive in an included header.
#[test]
fn zz_wp430_retained_using_directive_in_include() {
    let source = "int f() { return 100; }\n\
        namespace legacy {\n\
        namespace detail { int f() { return 3; } }\n\
        #include \"inc.h\"\n\
        int move_me() { return f(); }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() - 10; }\n";
    let header = "using namespace detail;\nint hold() { return 7; }\n";
    let tag = "zz-wp430-inc-udir";
    let done = converge(
        tag,
        &[("a.cpp", source), ("inc.h", header)],
        &one("a.cpp"),
        "stay legacy::hold()\n",
    );
    show(tag, &done);
    assert_safe(tag, &done);
}

/// An include line with a trailing comment, and an include of a header
/// that holds a whole conditional chain.
#[test]
fn zz_wp430_include_envelope_with_comment() {
    let source = "namespace legacy {\n\
        int before() { return 1; }\n\
        #include \"inc.h\" // members\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::before)() - 11; }\n";
    let header = "#if 1\nint hold() { return 7; }\n#endif\n";
    let tag = "zz-wp430-inc-comment";
    let done = converge(
        tag,
        &[("a.cpp", source), ("inc.h", header)],
        &one("a.cpp"),
        "stay legacy::hold()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// A stayer in an anonymous namespace component next to a mover in the
/// same unnamed namespace, with a call from the mover to the stayer.
#[test]
fn zz_wp430_anonymous_component_split() {
    let source = "namespace legacy {\n\
        namespace {\n\
        int hold() { return 7; }\n\
        int move_me() { return hold() - 4; }\n\
        }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() - 10; }\n";
    let tag = "zz-wp430-anon-split";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::(anonymous namespace)::hold()\n",
    );
    show(tag, &done);
    assert_safe(tag, &done);
}

fn adjacent_case(name: &str, middle: &str) -> Done {
    let source = format!(
        "namespace legacy {{\n\
         int first_move() {{ return 0; }}\n\
         {middle}\
         int move_me() {{ return 3; }}\n\
         }}\n\
         int main() {{ return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + $(legacy::together)() + $(legacy::first_move)() - 13; }}\n"
    );
    let tag = format!("zz-wp430-{name}");
    let done = converge(
        &tag,
        &[("a.cpp", &source)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\n",
    );
    show(&tag, &done);
    done
}

/// A retained ordinary member right before a retained conditional chain.
#[test]
fn zz_wp430_member_then_chain() {
    let done = adjacent_case(
        "member-then-chain",
        "int hold0() { return 1; }\n#if 1\nint hold() { return 7; }\nint together() { return 2; }\n#endif\n",
    );
    assert_t1_verified("member-then-chain", &done, &["a.cpp"]);
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// Two adjacent chains, each holding a stayer: the first chain's trailing
/// cut is the second chain's leading cut. They touch; they do not cross.
#[test]
fn zz_wp430_touching_chains_each_get_an_envelope() {
    let done = adjacent_case(
        "chain-then-chain",
        "#if 1\nint hold0() { return 1; }\n#endif\n#if 1\nint hold() { return 7; }\nint together() { return 2; }\n#endif\n",
    );
    assert_t1_verified("chain-then-chain", &done, &["a.cpp"]);
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
}

/// Control: the same two chains with a mover between them.
#[test]
fn zz_wp430_separated_chains_each_get_an_envelope() {
    let done = adjacent_case(
        "chain-gap-chain",
        "#if 1\nint hold0() { return 1; }\n#endif\nint gap_move() { return 0; }\n#if 1\nint hold() { return 7; }\nint together() { return 2; }\n#endif\n",
    );
    assert_t1_verified("chain-gap-chain", &done, &["a.cpp"]);
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// A member, a chain, then the member that shares nothing with the chain.
#[test]
fn zz_wp430_member_chain_member() {
    let done = adjacent_case(
        "member-glued-chain",
        "int hold0() { return 1; }\n#if 1\nint hold() { return 7; }\n#endif\nint together() { return 2; }\n",
    );
    assert_t1_verified("member-glued-chain", &done, &["a.cpp"]);
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// A complete chain holding a nested opening with its own movers: the
/// envelope must not retain the nested opening's text whole.
#[test]
fn zz_wp430_chain_with_nested_opening() {
    let source = "namespace legacy {\n\
        int together() { return 2; }\n\
        #if 1\n\
        int hold() { return 7; }\n\
        namespace inner { int in_move() { return 1; } }\n\
        #endif\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() + $(legacy::inner::in_move)() - 13; }\n";
    let tag = "zz-wp430-chain-nested";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    show(tag, &done);
    assert_safe(tag, &done);
}

/// A macro that writes only a using-directive, beside a stayer and a mover
/// whose unqualified call depends on it.
#[test]
fn zz_wp430_macro_written_directive_alone() {
    for (name, def) in [
        ("directive", "#define USE_DETAIL using namespace detail;"),
        ("alias", "#define USE_DETAIL namespace d2 = detail;"),
    ] {
        let call = if name == "alias" { "d2::f()" } else { "f()" };
        let source = format!(
            "int f() {{ return 100; }}\n{def}\n\
             namespace legacy {{\n\
             namespace detail {{ int f() {{ return 3; }} }}\n\
             int hold() {{ return 7; }}\n\
             USE_DETAIL\n\
             int move_me() {{ return {call}; }}\n\
             }}\n\
             int main() {{ return $(legacy::move_me)() + $(legacy::hold)() - 10; }}\n"
        );
        let tag = format!("zz-wp430-macro-{name}-alone");
        let done = converge(&tag, &[("a.cpp", &source)], &one("a.cpp"), "stay legacy::hold()\n");
        show(&tag, &done);
        assert_safe(&tag, &done);
    }
}

/// The guard for macro-written aliases and using-declarations: a staying
/// alias written by a macro whose target namespace moves. A global decoy
/// namespace of the same name would capture a retained, unrespelled alias.
#[test]
fn zz_wp430_macro_written_alias_that_stays() {
    for (name, decl, use_) in [
        ("alias", "#define ALIAS namespace d2 = detail;", "d2::f()"),
        ("using-decl", "#define ALIAS using detail::f;", "f()"),
    ] {
        let source = format!(
            "namespace detail {{ int f() {{ return 100; }} }}\n{decl}\n\
             namespace legacy {{\n\
             namespace detail {{ int f() {{ return 3; }} }}\n\
             ALIAS\n\
             int hold() {{ return {use_} + 4; }}\n\
             int move_me() {{ return 3; }}\n\
             }}\n\
             int main() {{ return $(legacy::move_me)() + $(legacy::hold)() - 10; }}\n"
        );
        let tag = format!("zz-wp430-macro-{name}-stays");
        let pol = if name == "alias" { "stay legacy::d2\nstay legacy::hold()\n" } else { "stay legacy::hold()\n" };
        let done = converge(&tag, &[("a.cpp", &source)], &one("a.cpp"), pol);
        show(&tag, &done);
        assert_safe(&tag, &done);
    }
}

/// A chain holding a nested opening, with a stayer right after it so that
/// the ordinary run would cut the chain and an envelope is considered.
#[test]
fn zz_wp430_envelope_over_nested_opening() {
    let source = "namespace legacy {\n\
        int together() { return 2; }\n\
        #if 1\n\
        int hold() { return 7; }\n\
        namespace inner { int in_move() { return 1; } int in_hold() { return 5; } }\n\
        #endif\n\
        int later_hold() { return 1; }\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() + $(legacy::inner::in_move)() + $(legacy::inner::in_hold)() + $(legacy::later_hold)() - 19; }\n";
    for pol in [
        "stay legacy::hold()\nstay legacy::later_hold()\n",
        "stay legacy::hold()\nstay legacy::later_hold()\nstay legacy::inner::in_hold()\n",
    ] {
        let tag = "zz-wp430-envelope-nested";
        let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), pol);
        show(tag, &done);
        assert_safe(tag, &done);
    }
}
