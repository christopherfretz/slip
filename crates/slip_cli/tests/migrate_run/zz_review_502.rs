//! Review probes for WP-502: the step-back oracle (image equals the run
//! that had the subject pinned from the start) on variants of each fixture.
use super::*;

// Item 4 variant: the definition precedes the split declaration.
#[test]
fn zz_split_definition_first_matches_the_pre_pinned_entity() {
    let root = test_root("zz502-def-first");
    pair(
        &root,
        "5",
        "namespace legacy{int y;} namespace legacy{extern int x,y;} namespace legacy{int z;}\n",
        &[],
        "stay legacy::x\n",
        "stay legacy::y\n",
    );
}

// Item 4 variant: the declarations sit in a header, the definitions in
// the source file.
#[test]
fn zz_split_across_header_matches_the_pre_pinned_entity() {
    let root = test_root("zz502-header");
    let image = pair(
        &root,
        "5",
        "#include \"api.h\"\nnamespace legacy{int y;} namespace legacy{int z;}\n",
        &[("api.h", "namespace legacy{extern int x,y;}\n")],
        "stay legacy::x\n",
        "stay legacy::y\n",
    );
    assert!(image.patch.contains("namespace acme{int z;}"), "{}", image.patch);
}

// Item 3 variant: both invocations in one file.
#[test]
fn zz_single_file_definition_repair_matches_both_pre_pinned_deliveries() {
    let root = test_root("zz502-one-file");
    let source = "#define DECL(T) namespace legacy { struct T {}; }\nnamespace acme { struct Conflict {}; }\nDECL(Fine)\nDECL(Conflict)\nnamespace legacy { struct Independent {}; }\n";
    pair(&root, "5", source, &[], "", "stay legacy::Fine\nstay legacy::Conflict\n");
}

// Item 2 variant: a definition delivering two declarators, one colliding.
#[test]
fn zz_definition_two_members_matches_the_pre_pinned_delivery() {
    let root = test_root("zz502-two-members");
    let source = "namespace acme { int Conflict; }\n#define DECL(T) namespace legacy { T Conflict; T Other; }\nDECL(int)\nnamespace legacy { int spare; }\n";
    pair(&root, "5", source, &[], "", "stay legacy::Conflict\nstay legacy::Other\n");
}

// Item 4 twin: an entity whose body uses the held one unqualified. Either
// it is requalified or it stays; the image must equal the pre-pinned run.
#[test]
fn zz_split_dependent_user_matches_the_pre_pinned_entity() {
    let root = test_root("zz502-dependent");
    pair(
        &root,
        "5",
        "namespace legacy{extern int x,y;} namespace legacy{int y;} namespace legacy{int z(){return y;}}\n",
        &[],
        "stay legacy::x\n",
        "stay legacy::y\n",
    );
}
