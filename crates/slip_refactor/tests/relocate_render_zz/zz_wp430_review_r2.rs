//! Round-two review probes for WP-430: certified enclosing spans that share
//! a cut (touching envelopes of different kinds) must each hold only their
//! own movers, with Clang and verification accepting the image.

use super::*;

fn show(tag: &str, done: &Done) {
    eprintln!("{tag}: rounds {:?}\n{}\n{}", done.rounds, done.summary(), t1_images(done));
}

/// A conditional chain whose `#endif` line is followed at once by an
/// include line that writes a stayer and a mover.
#[test]
fn zz_wp430r2_chain_touching_an_include_line() {
    let source = "namespace legacy {\n\
        int first_move() { return 0; }\n\
        #if 1\nint hold0() { return 1; }\n#endif\n\
        #include \"includes.h\"\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + \
        $(legacy::together)() + $(legacy::first_move)() - 13; }\n";
    let header = "int hold() { return 7; }\nint together() { return 2; }\n";
    let tag = "zz-wp430r2-chain-include";
    let done = converge(
        tag,
        &[("a.cpp", source), ("includes.h", header)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// A conditional chain followed at once by one invocation that writes a
/// stayer and a mover.
#[test]
fn zz_wp430r2_chain_touching_a_shared_invocation() {
    let source = "#define PAIR int hold() { return 7; } int together() { return 2; }\n\
        namespace legacy {\n\
        int first_move() { return 0; }\n\
        #if 1\nint hold0() { return 1; }\n#endif\n\
        PAIR\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + \
        $(legacy::together)() + $(legacy::first_move)() - 13; }\n";
    let tag = "zz-wp430r2-chain-macro";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// An include line followed at once by a shared invocation, both holding
/// a stayer and a mover.
#[test]
fn zz_wp430r2_include_touching_a_shared_invocation() {
    let source = "#define PAIR int hold() { return 7; } int together() { return 2; }\n\
        namespace legacy {\n\
        int first_move() { return 0; }\n\
        #include \"includes.h\"\n\
        PAIR\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + \
        $(legacy::together)() + $(legacy::first_move)() + $(legacy::inc_move)() - 14; }\n";
    let header = "int hold0() { return 1; }\nint inc_move() { return 1; }\n";
    let tag = "zz-wp430r2-include-macro";
    let done = converge(
        tag,
        &[("a.cpp", source), ("includes.h", header)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"), "{}", done.summary());
    assert!(done.stays("legacy::inc_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// Three chains in a row, each with a stayer; the middle one also holds a
/// mover. Only that mover is pinned.
#[test]
fn zz_wp430r2_three_touching_chains() {
    let source = "namespace legacy {\n\
        int first_move() { return 0; }\n\
        #if 1\nint hold0() { return 1; }\n#endif\n\
        #if 1\nint hold() { return 7; }\nint together() { return 2; }\n#endif\n\
        #if 1\nint hold2() { return 1; }\n#endif\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + \
        $(legacy::hold2)() + $(legacy::together)() + $(legacy::first_move)() - 14; }\n";
    let tag = "zz-wp430r2-three-chains";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\nstay legacy::hold2()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// A chain with an `#else` branch, touching a second chain.
#[test]
fn zz_wp430r2_else_chain_touching_a_chain() {
    let source = "namespace legacy {\n\
        int first_move() { return 0; }\n\
        #if 0\nint hold0() { return 9; }\n#else\nint hold0() { return 1; }\n#endif\n\
        #ifdef __cplusplus\nint hold() { return 7; }\nint together() { return 2; }\n#endif\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + \
        $(legacy::together)() + $(legacy::first_move)() - 13; }\n";
    let tag = "zz-wp430r2-else-chain";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}

/// Touching chains whose first chain also holds a mover: the mover between
/// the two stayers ends each stayer's ordinary run inside its chain, so no
/// envelope is needed and every mover moves.
#[test]
fn zz_wp430r2_touching_chains_both_with_movers() {
    let source = "namespace legacy {\n\
        int first_move() { return 0; }\n\
        #if 1\nint hold0() { return 1; }\nint with0() { return 1; }\n#endif\n\
        #if 1\nint hold() { return 7; }\nint together() { return 2; }\n#endif\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::hold0)() + \
        $(legacy::with0)() + $(legacy::together)() + $(legacy::first_move)() - 14; }\n";
    let tag = "zz-wp430r2-both-movers";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::hold0()\n",
    );
    show(tag, &done);
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(!done.stays("legacy::together()"), "{}", done.summary());
    assert!(!done.stays("legacy::with0()"), "{}", done.summary());
    assert!(!done.stays("legacy::first_move()"), "{}", done.summary());
    assert!(!done.stays("legacy::move_me()"), "{}", done.summary());
}
