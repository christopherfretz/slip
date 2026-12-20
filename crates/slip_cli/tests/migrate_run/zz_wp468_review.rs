//! Review probes for WP-468 (round 1): the real LLVM shapes and attacks the
//! package's own fixtures simplify.
use super::wp438_judge::{run_configured, run_with_options};
use super::wp463_ladders::{report, rows};
use super::*;

fn fixture(tag: &str, src: &str, extra: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "5", src, "", extra, &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let mut files = vec!["m.cpp"];
    files.extend(extra.iter().filter_map(|(f, _)| {
        Path::new(f).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp")).then_some(*f)
    }));
    assert!(
        matches!(get_str(&summary, "stop_reason"), Some("refusal_free" | "base_verified")),
        "{tag} {patch} {:?}",
        report(&summary)
    );
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &files, &patch);
    (summary, patch)
}

/// LLVM_YAML_IS_SEQUENCE_VECTOR_IMPL as LLVM 19 writes it: two openings, a
/// static_assert naming the root as a qualifier, a FLOW parameter, reached
/// through two outer macros, one argument already qualified with the root.
#[test]
fn zz_wp468_real_yaml_shape() {
    let header = r#"namespace legacy { struct StringRef {}; namespace yaml {
template<class T> struct SequenceElementTraits {};
template<class A, class B> struct is_same { static const bool value = false; };
template<class A> struct is_same<A, A> { static const bool value = true; };
} }
#define SEQ_IMPL(TYPE, FLOW) \
  namespace legacy { \
  namespace yaml { \
  static_assert(!is_same<TYPE, legacy::StringRef>::value, "types you control"); \
  template <> struct SequenceElementTraits<TYPE> { \
    static const bool flow = FLOW; \
  }; \
  } \
  }
#define SEQ(type) SEQ_IMPL(type, false)
#define SEQ_FLOW(type) SEQ_IMPL(type, true)
"#;
    let (s, p) = fixture(
        "zz-wp468-real-yaml",
        "#include \"traits.h\"\nnamespace legacy { struct Arg {}; }\nSEQ(legacy::Arg)\n",
        &[
            ("traits.h", header),
            (
                "b.cpp",
                "#include \"traits.h\"\nstruct Local {};\nSEQ_FLOW(Local)\n\
                 bool use() { return legacy::yaml::SequenceElementTraits<Local>::flow; }\n",
            ),
        ],
    );
    let defs = rows(report(&s), "macro_definitions");
    assert!(
        defs.iter().any(|d| get_str(d, "name") == Some("SEQ_IMPL")
            && get_str(d, "reason") == Some("proposed")),
        "{defs:?}"
    );
    assert!(p.contains("namespace acme"), "{p}\n{defs:?}");
    // The brief's gap site is the specialisation's name in this body: the
    // macro_body class must be empty once the definition is proposed.
    let counts = get_field(report(&s), "counts").unwrap();
    let held: Vec<_> = rows(report(&s), "sites")
        .iter()
        .filter(|r| format!("{:?}", get_field(r, "classes")).contains("macro_body"))
        .collect();
    assert!(get_field(counts, "macro_body").is_none(), "{counts:?}\n{held:?}\n{p}");
}

/// The package's own wp468_yaml fixture, with the macro_body class checked.
#[test]
fn zz_wp468_package_yaml_leaves_no_macro_body_site() {
    let header = r"namespace legacy { namespace yaml { template<class T> struct Traits {}; } struct A {}; }
#define IMPL(T) namespace legacy { namespace yaml { template<> struct Traits<T> {}; } }
#define SPEC(T) IMPL(T)
";
    let (s, p) = fixture(
        "zz-wp468-yaml-counts",
        "#include \"traits.h\"\nSPEC(legacy::A)\n",
        &[("traits.h", header), ("b.cpp", "#include \"traits.h\"\nSPEC(int)\n")],
    );
    assert!(p.contains("IMPL(T) namespace acme"), "{p}");
    let counts = get_field(report(&s), "counts").unwrap();
    let held: Vec<_> = rows(report(&s), "sites")
        .iter()
        .filter(|r| format!("{:?}", get_field(r, "classes")).contains("macro_body"))
        .collect();
    assert!(get_field(counts, "macro_body").is_none(), "{counts:?}\n{held:?}\n{p}");
}

/// LLVM_INSTANTIATE_REGISTRY as LLVM 19 writes it: out-of-line static member
/// definitions of a class template and explicit instantiations of members.
#[test]
fn zz_wp468_real_registry_shape() {
    let header = r#"namespace legacy {
template <typename T> class Registry {
public:
  struct node { node *Next = nullptr; };
  static node *Head, *Tail;
  static void add_node(node *N);
};
}
#define INST(REGISTRY_CLASS) \
  namespace legacy { \
  template<typename T> typename Registry<T>::node *Registry<T>::Head = nullptr; \
  template<typename T> typename Registry<T>::node *Registry<T>::Tail = nullptr; \
  template<typename T> \
  void Registry<T>::add_node(typename Registry<T>::node *N) { \
    if (Tail) Tail->Next = N; else Head = N; Tail = N; \
  } \
  template Registry<REGISTRY_CLASS>::node *Registry<REGISTRY_CLASS>::Head; \
  template void Registry<REGISTRY_CLASS>::add_node(Registry<REGISTRY_CLASS>::node *); \
  }
"#;
    let (s, p) = fixture(
        "zz-wp468-real-registry",
        "#include \"reg.h\"\nstruct Plugin {};\nINST(Plugin)\n",
        &[("reg.h", header)],
    );
    let defs = rows(report(&s), "macro_definitions");
    assert!(
        defs.iter()
            .any(|d| get_str(d, "name") == Some("INST") && get_str(d, "reason") == Some("proposed")),
        "{defs:?}"
    );
    assert!(p.contains("INST(REGISTRY_CLASS)") && p.contains("namespace acme"), "{p}\n{defs:?}");
}

/// The disagreeing expansion is reached only through an outer macro's rescan.
#[test]
fn zz_wp468_rescan_only_disagreement_is_listed() {
    let header = "#define IMPL(T) namespace legacy { struct T {}; }\n#define OUT(T) IMPL(T)\n";
    let (s, p) = fixture(
        "zz-wp468-rescan-disagree",
        "#include \"defs.h\"\nIMPL(A)\n",
        &[("defs.h", header), ("b.cpp", "#include \"defs.h\"\nnamespace shadow { OUT(B) }\n")],
    );
    assert!(!p.contains("IMPL(T) namespace acme"), "{p}");
    let defs = rows(report(&s), "macro_definitions");
    let d = defs.iter().find(|d| get_str(d, "name") == Some("IMPL")).unwrap();
    assert_eq!(get_str(d, "reason"), Some("other_namespace shadow::legacy"), "{d:?}");
    let at = rows(d, "invocations")
        .iter()
        .find(|i| get_field(i, "disagrees") == Some(&Value::Bool(true)))
        .unwrap();
    assert!(get_str(at, "path").unwrap().ends_with("b.cpp"), "{at:?}");
    assert_eq!(get_u64(at, "line"), Some(2), "{at:?}");
}

/// The same definition expanded by a second command whose flags make the
/// root's spelling an object-like macro there.
#[test]
fn zz_wp468_other_flags_command_disagrees() {
    let root = test_root("zz-wp468-flags-macro");
    let s = run_configured(
        &root,
        "4",
        "#include \"defs.h\"\nDECL(A)\n",
        "",
        &[
            ("defs.h", "#define DECL(T) namespace legacy { struct T {}; }\n"),
            ("b.cpp", "#include \"defs.h\"\nDECL(B)\n"),
        ],
        &["--site-ladders"],
        |db| {
            let raw = fs::read_to_string(db).unwrap();
            let at = raw.rfind("\"-std=c++20\"").unwrap();
            let mut out = raw.clone();
            out.insert_str(at + "\"-std=c++20\"".len(), ", \"-Dlegacy=elsewhere\"");
            fs::write(db, out).unwrap();
        },
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("DECL(T) namespace acme"), "{patch}");
    let defs = rows(report(&s), "macro_definitions");
    let d = defs.iter().find(|d| get_str(d, "name") == Some("DECL")).unwrap();
    assert_eq!(get_str(d, "reason"), Some("invoked"), "{d:?}");
}

/// A BEGIN/END pair: the close is in another invocation, so the opening is
/// not enclosed and the definition stays on the file-cut path (brief (i)).
#[test]
fn zz_wp468_begin_end_pair_is_not_a_definition_write() {
    let (s, p) = fixture(
        "zz-wp468-begin-end",
        "#include \"ns.h\"\nNS_BEGIN\nstruct A {};\nNS_END\nint use() { return sizeof(legacy::A); }\n",
        &[("ns.h", "#define NS_BEGIN namespace legacy {\n#define NS_END }\n")],
    );
    assert!(!p.contains("NS_BEGIN namespace acme"), "{p}");
    let defs = rows(report(&s), "macro_definitions");
    assert!(
        !defs.iter().any(|d| get_str(d, "name") == Some("NS_BEGIN")
            && get_str(d, "reason") == Some("proposed")),
        "{defs:?}"
    );
}
