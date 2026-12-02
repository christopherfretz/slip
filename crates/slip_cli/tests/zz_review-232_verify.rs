// Review-232 probes (not for merge): hand-made wrong images verified under the planner's
// own kept export (`cases::planner_kept`). Included at the end of
// `relocate_render_verify.rs`.

fn zz232_verify(name: &str, pre: &str, post: &str, kept: &[slip_model::Digest], stays: &[&str]) -> Outcome {
    let root = tree(name, pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let img = Image { kept_keys: kept, ..image(&p, &q, stays) };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img).unwrap_or_else(Outcome::Failed);
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    eprintln!("zz232 {name}: {o:?}\n{declared}");
    o
}

const ZZ232_AU_PRE: &str = "namespace legacy { static union { int au; float af; }; inline int mv() { return 7; } }\n\
                            int u() { return legacy::au + legacy::mv(); }\n";

#[test]
fn zz232_anon_union_wrong_images() {
    let kept = cases::planner_kept("zz232_au", &[("a.cpp", ZZ232_AU_PRE)], &[("a.cpp", &[])], "stay legacy::au\n");
    eprintln!("kept {kept:?}");
    let right = "namespace legacy { static union { int au; float af; }; }\n\
                 namespace acme { inline int mv() { return 7; } }\n\
                 int u() { return legacy::au + acme::mv(); }\n";
    let wrong_moved = "namespace acme { static union { int au; float af; }; inline int mv() { return 7; } }\n\
                       int u() { return acme::au + acme::mv(); }\n";
    let wrong_type = "namespace legacy { static union { int au; double af; }; }\n\
                      namespace acme { inline int mv() { return 7; } }\n\
                      int u() { return legacy::au + acme::mv(); }\n";
    let wrong_named = "namespace legacy { static union { int au; float af; } obj; }\n\
                       namespace acme { inline int mv() { return 7; } }\n\
                       int u() { return legacy::obj.au + acme::mv(); }\n";
    // The union object stays, but a second anonymous union is added in `legacy`.
    let wrong_extra = "namespace legacy { static union { int au; float af; }; static union { int au2; float af2; }; }\n\
                       namespace acme { inline int mv() { return 7; } }\n\
                       int u() { return legacy::au + acme::mv(); }\n";
    let mut bad = Vec::new();
    match zz232_verify("zz232-au-right", ZZ232_AU_PRE, right, &kept, &["legacy::au"]) {
        Outcome::Verified => {}
        o => bad.push(format!("right rejected: {o:?}")),
    }
    for (n, post) in [("moved", wrong_moved), ("type", wrong_type), ("named", wrong_named), ("extra", wrong_extra)] {
        if zz232_verify(&format!("zz232-au-{n}"), ZZ232_AU_PRE, post, &kept, &["legacy::au"]) == Outcome::Verified {
            bad.push(format!("wrong image `{n}` VERIFIED"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

const ZZ232_UD_PRE: &str = "namespace ext { struct E { int e; }; }\n\
                            namespace ext2 { struct E { int e; }; }\n\
                            namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
                            namespace legacy { inline int mv() { return 1; } }\n\
                            int u() { return legacy::S{{1}}.x.e + legacy::mv(); }\n";

#[test]
fn zz232_udir_wrong_images() {
    let kept = cases::planner_kept("zz232_ud", &[("a.cpp", ZZ232_UD_PRE)], &[("a.cpp", &[])], "stay legacy::S\n");
    eprintln!("kept {kept:?}");
    let head = "namespace ext { struct E { int e; }; }\nnamespace ext2 { struct E { int e; }; }\n";
    let tail = "namespace acme { inline int mv() { return 1; } }\n\
                int u() { return legacy::S{{1}}.x.e + acme::mv(); }\n";
    let right = format!("{head}namespace legacy {{ using namespace ::ext; struct S {{ E x; }}; }}\n{tail}");
    let removed = format!("{head}namespace legacy {{ struct S {{ ::ext::E x; }}; }}\n{tail}");
    let moved = format!(
        "{head}namespace acme {{ using namespace ::ext; }}\nnamespace legacy {{ struct S {{ ::ext::E x; }}; }}\n{tail}"
    );
    let retarget =
        format!("{head}namespace legacy {{ using namespace ::ext2; struct S {{ ::ext::E x; }}; }}\n{tail}");
    let semantic = format!("{head}namespace legacy {{ using namespace ::ext2; struct S {{ E x; }}; }}\n{tail}");
    let dup = format!(
        "{head}namespace legacy {{ using namespace ::ext; struct S {{ E x; }}; }}\n\
         namespace acme {{ using namespace ::ext; }}\n{tail}"
    );
    let twice = format!(
        "{head}namespace legacy {{ using namespace ::ext; using namespace ::ext; struct S {{ E x; }}; }}\n{tail}"
    );
    let mut bad = Vec::new();
    match zz232_verify("zz232-ud-right", ZZ232_UD_PRE, &right, &kept, &["legacy::S"]) {
        Outcome::Verified => {}
        o => bad.push(format!("right rejected: {o:?}")),
    }
    for (n, post) in [
        ("removed", &removed),
        ("moved", &moved),
        ("retarget", &retarget),
        ("semantic", &semantic),
        ("dup", &dup),
        ("twice", &twice),
    ] {
        if zz232_verify(&format!("zz232-ud-{n}"), ZZ232_UD_PRE, post, &kept, &["legacy::S"]) == Outcome::Verified {
            bad.push(format!("wrong image `{n}` VERIFIED"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
