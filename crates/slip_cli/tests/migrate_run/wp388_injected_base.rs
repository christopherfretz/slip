//! A base's injected-class-name stays as written (`spec/migrate.md` §11,
//! "Written name": Kiln's injected-class finds carry no independent namespace
//! binding). Since Kiln WP-5069 (Kiln spec/ast.md §18.2, §18.7.2) every name
//! that class-scope lookup finds as a base's injected-class-name is a
//! `how=injected` row with the base in `found`: a friend, a class-key friend,
//! a using-declaration's qualifier, a parameter type, and the template name of
//! a template-id ([temp.local]/1). Each is a class-scope find, so the
//! requalifier writes it as is even when the base's template argument moves;
//! read as a namespace find, the name was respelled into the target
//! namespace, where the template is not.
use super::*;

/// Runs `slip migrate run` (`legacy` to `acme`) over one file and checks that
/// the plan is refusal free and edits `value.cpp`, that the image compiles,
/// and that it holds every `kept` text.
/// WP-405: a case `held` by a Kiln refusal checks it instead (see
/// [`held_by_kiln`]).
fn injected_case(name: &str, source: &str, policy: &str, kept: &[&str], held: Option<Held>) {
    let root = test_root(name);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let file = src.join("value.cpp");
    fs::write(&file, source).unwrap();
    let summary = run_migrate(&root, &src, &["value.cpp"], Some(policy), None);
    if held.is_some_and(|held| held_by_kiln(name, &summary, held)) {
        return;
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let mapped = unit(&summary, "/value.cpp");
    assert_eq!(get_field(mapped, "final_map_failed"), Some(&Value::Bool(false)));
    assert!(strs(mapped, "refusal_reasons").is_empty(), "{summary:?}");
    let vfs = root.join("vfs.json");
    for text in kept {
        assert_image_contains(&vfs, "value.cpp", text);
    }
    let post = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only", "-ivfsoverlay"])
        .arg(&vfs)
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        post.status.success(),
        "the migrated image must compile: {}",
        String::from_utf8_lossy(&post.stderr)
    );
}

/// The shape of `llvm/Support/BinaryStreamRef.h` and `TypeSize.h`: the base
/// template and the derived class stay, the base's template argument moves.
/// (The derived class cannot move without its base: it stays with the
/// primary it depends on, rule S7.)
///
/// WP-405: held by Kiln (`NoEvidence`, not yet a request): Kiln refuses the
/// moved `Stream` in the base clause `RefBase<Ref, Stream>`; its unit is pinned
/// and nothing moves.
#[test]
fn wp388_injected_base_template_id_stays_as_written() {
    injected_case(
        "wp388-injected-base-template-id",
        "namespace legacy {\n\
         template <class RefType, class StreamType> class RefBase {\n\
         protected:\n\
           RefBase() = default;\n\
           int len() const { return 0; }\n\
         };\n\
         class Stream { public: virtual ~Stream() = default; };\n\
         class Ref : public RefBase<Ref, Stream> {\n\
           friend RefBase<Ref, Stream>;\n\
           friend class RefBase<Ref, Stream>;\n\
           friend RefBase;\n\
         public:\n\
           using RefBase<Ref, Stream>::len;\n\
           Ref(const RefBase<Ref, Stream> &) {}\n\
           Ref() = default;\n\
         };\n\
         }\n\
         int use() { legacy::Ref r; return r.len(); }\n",
        "stay legacy::RefBase\nstay legacy::Ref\n",
        &[
            "friend RefBase<Ref, ::acme::Stream>;",
            "friend class RefBase<Ref, ::acme::Stream>;",
            "friend RefBase;",
            "using RefBase<Ref, ::acme::Stream>::len;",
            "Ref(const RefBase<Ref, ::acme::Stream> &)",
        ],
        Some(NO_EVIDENCE),
    );
}

/// The shape of `unittests/Support/TrailingObjectsTest.cpp`: a class outside
/// the migrated namespace names its staying base through the base's injected
/// name, plain (`friend TrailingObjects;`) and as a template-id.
#[test]
fn wp388_injected_base_outside_the_namespace_stays_as_written() {
    injected_case(
        "wp388-injected-base-outside",
        "namespace legacy {\n\
         template <class D, class T> class TO {\n\
         protected:\n\
           TO() = default;\n\
           static int f() { return 0; }\n\
         };\n\
         struct Moves {};\n\
         }\n\
         using namespace legacy;\n\
         namespace {\n\
         class Class1 final : protected TO<Class1, short> {\n\
           friend TO;\n\
           friend TO<Class1, short>;\n\
         public:\n\
           static int g() { return f(); }\n\
         };\n\
         }\n\
         int use() { return Class1::g(); }\n",
        "stay legacy::TO\n",
        &["using namespace ::acme;", "friend TO;", "friend TO<Class1, short>;"],
        None,
    );
}
