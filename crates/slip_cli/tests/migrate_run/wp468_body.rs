//! WP-468. The edited span is a single name in the replacement list.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn fixture(tag: &str, src: &str, extra: &[(&str, &str)]) -> (Value, String) {
    fixture_at(&test_root(tag), tag, src, extra)
}

fn fixture_at(root: &Path, tag: &str, src: &str, extra: &[(&str, &str)]) -> (Value, String) {
    let summary = run_with_options(root, "5", src, "", extra, &["--site-ladders"]);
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

#[test]
fn wp468_yaml() {
    let header = r"namespace legacy { namespace yaml { template<class T> struct Traits {}; } struct A {}; }
#define IMPL(T) namespace legacy { namespace yaml { template<> struct Traits<T> {}; } }
#define SPEC(T) IMPL(T)
";
    let (s, p) = fixture(
        "wp468-yaml",
        "#include \"traits.h\"\nSPEC(legacy::A)\n",
        &[("traits.h", header), ("b.cpp", "#include \"traits.h\"\nSPEC(int)\n")],
    );
    assert!(p.contains("IMPL(T) namespace acme"), "{s:?}");
    assert!(p.contains("SPEC(acme::A)"));
    assert!(get_field(get_field(report(&s), "counts").unwrap(), "macro_body").is_none());
    let defs = rows(report(&s), "macro_definitions");
    assert_eq!(defs.len(), 1);
    assert_eq!(get_u64(&defs[0], "owned_entities"), Some(2));
    let census = get_field(&s, "stayer_census").unwrap();
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(census, "movers"), Some(4), "{census:?}");
    assert_eq!(get_u64(census, "stayers"), Some(0), "{census:?}");
    assert!(rows(report(&s), "moved_without_span").is_empty());
    let written = get_field(census, "written_declarations").unwrap();
    assert_eq!(get_u64(written, "movers"), Some(4));
    assert_eq!(get_u64(written, "stayers"), Some(0));
    let names: Vec<_> = rows(report(&s), "sites")
        .iter()
        .filter(|r| {
            get_u64(r, "lo") == get_u64(&defs[0], "lo")
                && get_str(r, "path") == get_str(&defs[0], "path")
        })
        .collect();
    assert_eq!(names.len(), 1);
    assert_eq!(get_u64(names[0], "rung"), Some(1));
    assert_eq!(rows(&defs[0], "invocations").len(), 2);
}

#[test]
fn wp468_registry() {
    let (s, p) = fixture(
        "wp468-registry",
        r"namespace legacy { template<class T> struct Registry { int n; }; }
#define INSTANTIATE(T) namespace legacy { template struct Registry<T>; }
INSTANTIATE(int)
",
        &[],
    );
    assert!(p.contains("INSTANTIATE(T) namespace acme"), "{s:?}");
}

#[test]
fn wp468_readonly() {
    let (s, p) = fixture(
        "wp468-readonly",
        "#define DECL(T) namespace legacy { struct T {}; }\nDECL(Owned)\n#include \"dep/use.h\"\n",
        &[("dep/use.h", "DECL(Thing)\n")],
    );
    assert!(p.is_empty(), "{p}");
    let d = &rows(report(&s), "macro_definitions")[0];
    assert_eq!(get_str(d, "reason"), Some("read_only_invocation"), "{d:?}");
    assert_eq!(get_u64(d, "owned_invocations"), Some(1));
    assert_eq!(get_u64(d, "owned_entities"), Some(1));
    assert_eq!(get_u64(get_field(&s, "stayer_census").unwrap(), "stayers"), Some(1));
    assert_eq!(get_u64(report(&s), "judge_rounds"), Some(1));
    assert!(
        rows(d, "invocations")
            .iter()
            .any(|i| get_field(i, "read_only") == Some(&Value::Bool(true))
                && get_u64(i, "line") == Some(1)
                && get_u64(i, "column") == Some(1))
    );
}

#[test]
fn wp468_disagreement() {
    let header = r"#define DECL(T) namespace legacy { struct T {}; }
#define OTHER(T) namespace legacy { struct T {}; }
#define PASTE legacy##_x
#define PARAM(legacy) struct legacy {};
#define STR_I(x) #x
#define STR(x) STR_I(x)
#define MIX(T) namespace legacy { struct T {}; }
";
    let (s, p) = fixture(
        "wp468-disagreement",
        "#include \"decl.h\"\nDECL(A)\nMIX(B)\nint PASTE;\nPARAM(C)\n",
        &[
            ("decl.h", header),
            (
                "b.cpp",
                "#include \"decl.h\"\nnamespace shadow { DECL(Q) }\nconst char *s = STR(MIX(E));\n",
            ),
        ],
    );
    assert!(!p.contains("namespace acme"));
    let defs = rows(report(&s), "macro_definitions");
    for (name, why) in [
        ("DECL", "other_namespace shadow::legacy"),
        ("OTHER", "unused"),
        ("PASTE", "pasted"),
        ("PARAM", "parameter"),
        ("MIX", "stringized"),
    ] {
        assert!(
            defs.iter()
                .any(|d| get_str(d, "name") == Some(name) && get_str(d, "reason") == Some(why)),
            "{defs:?}"
        );
    }
}
#[test]
fn wp468_refuted() {
    let (s, p) = fixture(
        "wp468-refuted",
        r#"#include "decl.h"
DECL(Fine)
namespace legacy { struct Independent {}; }
"#,
        &[
            ("decl.h", "#define DECL(T) namespace legacy { struct T {}; }\n"),
            (
                "b.cpp",
                "#include \"decl.h\"\nnamespace acme { struct Conflict {}; }\nDECL(Conflict)\n",
            ),
        ],
    );
    let report = report(&s);
    assert!(
        p.contains("namespace acme { struct Independent") && !p.contains("#define"),
        "{report:?}"
    );
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    let [def] = rows(report, "macro_definitions") else { panic!("{report:?}") };
    assert_eq!(get_str(def, "name"), Some("DECL"));
    assert_eq!(get_u64(def, "lo"), Some(26));
    assert!(get_str(def, "path").unwrap().ends_with("decl.h"));
    assert_eq!(get_str(def, "reason"), Some("physical_stay"));
    assert_eq!(rows(def, "subjects").len(), 2);
    assert_eq!(rows(def, "invocations").len(), 2);
    let at = rows(report, "sites")
        .iter()
        .find(|r| {
            get_u64(r, "lo") == Some(26)
                && get_str(r, "path").is_some_and(|f| f.ends_with("decl.h"))
        })
        .unwrap();
    assert_eq!(get_u64(at, "rung"), Some(0));
    assert_eq!(get_u64(&rows(at, "refutations")[0], "rung"), Some(1));
    let [trial, last] = rows(report, "blame") else { panic!("{report:?}") };
    let [hit] = rows(trial, "refutations") else { panic!("{trial:?}") };
    assert_eq!(get_str(hit, "reason"), Some("diagnostic"));
    assert_eq!(get_str(hit, "blame"), Some("edited"));
    assert_eq!(get_u64(trial, "units_refuted"), Some(0));
    assert_eq!(get_u64(trial, "sites_refuted"), Some(1));
    for key in ["path", "lo", "hi"] {
        assert_eq!(hit.get("target").unwrap().get(key), at.get(key));
    }
    assert_eq!(get_str(&rows(at, "refutations")[0], "reason"), Some("diagnostic"));
    let [step] = rows(report, "replans") else { panic!("{report:?}") };
    assert_eq!(rows(step, "pins"), rows(def, "subjects"));
    assert_eq!(rows(report, "pins").len(), 2);
    for pin in rows(report, "pins") {
        assert_eq!(get_str(pin, "repair"), Some("macro_body"));
        assert_eq!(get_u64(pin, "rung"), Some(1));
        assert_eq!(pin.get("verify_round"), trial.get("verify_round"));
        for key in ["path", "lo", "hi"] {
            assert_eq!(pin.get(key), at.get(key));
        }
    }
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(get_u64(report, "judge_rounds"), Some(2));
}

// Same argument name and collision across commands. An ordinary
// declaration outside DECL has no connection to the definition write.
#[test]
fn wp502_declaration_delivery_or_bare_unit_in_both_observer_orders() {
    let main = "#include \"decl.h\"\nDECL(Fine)\nnamespace legacy { struct Independent {}; }\n";
    let header = "#define DECL(T) namespace legacy { struct T {}; }\n";
    for delivered in [true, false] {
        let declaration =
            if delivered { "DECL(Conflict)" } else { "namespace legacy { struct Conflict {}; }" };
        let other = format!(
            "#include \"decl.h\"\nnamespace acme {{ struct Conflict {{}}; }}\n{declaration}\n"
        );
        let mut first_patch = None;
        for reverse in [false, true] {
            let root = test_root("wp502-delivery");
            let s = wp438_judge::run_configured(
                &root,
                "5",
                main,
                "",
                &[("decl.h", header), ("b.cpp", &other)],
                &["--site-ladders"],
                |db| {
                    if reverse {
                        write_cdb(
                            db.parent().unwrap(),
                            oracle::oracle().as_command_word(),
                            &["b.cpp", "m.cpp"],
                        );
                    }
                },
            );
            let r = report(&s);
            let [trial, last] = rows(r, "blame") else { panic!("{r:?}") };
            let [hit] = rows(trial, "refutations") else { panic!("{trial:?}") };
            let expected = if delivered { "edited" } else { "unit" };
            assert_eq!(get_str(hit, "blame"), Some(expected));
            assert_eq!(get_u64(trial, "units_refuted"), Some(u64::from(!delivered)));
            assert_eq!(get_u64(trial, "sites_refuted"), Some(u64::from(delivered)));
            assert!(rows(last, "refutations").is_empty());
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert_eq!(patch.contains("+#define DECL(T) namespace acme"), !delivered, "{patch}");
            assert!(patch.contains("+namespace acme { struct Independent"), "{patch}");
            assert_eq!(&patch, first_patch.get_or_insert_with(|| patch.clone()));
        }
    }
}

#[test]
fn wp468_definitions() {
    let (s, p) = fixture(
        "wp468-definitions",
        r#"#include "dep/defs.h"
FOREIGN(F)
#define DECL(T) namespace legacy { struct T {}; }
DECL(A)
#undef DECL
#define DECL(T) namespace legacy { struct T {}; }
namespace shadow { DECL(B) }
#define BOTH(T) namespace legacy::nested { struct T {}; inline int use(T){return ::legacy::f();} }
namespace legacy { inline int f(){return 0;} }
BOTH(C)
"#,
        &[("dep/defs.h", "#define FOREIGN(T) namespace legacy { struct T {}; }\n")],
    );
    assert!(
        p.contains("+#define BOTH(T) namespace acme::nested") && p.contains("::acme::f()"),
        "{s:?}"
    );
    assert_eq!(p.matches("+#define DECL(T) namespace acme").count(), 1);
    let defs = rows(report(&s), "macro_definitions");
    assert!(defs.iter().any(|r| get_str(r, "reason") == Some("read_only_definition")));
}

#[test]
fn wp468_distinct_arms_and_flags() {
    let root = test_root("wp468-flags");
    let header = r"#define COMMON(T) namespace legacy { struct T {}; }
#ifdef ALT
#define ARM(T) namespace legacy { struct T {}; }
#else
#define ARM(T) namespace legacy { struct T {}; }
#endif
";
    let s = wp438_judge::run_configured(
        &root,
        "4",
        "#include \"defs.h\"\nCOMMON(A)\nARM(B)\n",
        "",
        &[("defs.h", header), ("b.cpp", "#include \"defs.h\"\nCOMMON(C)\n")],
        &["--site-ladders"],
        |db| {
            let raw = fs::read_to_string(db).unwrap();
            fs::write(db, raw.replacen("\"-std=c++20\"", "\"-std=c++20\", \"-DALT\"", 1)).unwrap();
        },
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let defs = rows(report(&s), "macro_definitions");
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"), "{defs:?}");
    assert_eq!(patch.matches("+#define COMMON(T) namespace acme").count(), 1);
    assert_eq!(patch.matches("+#define ARM(T) namespace acme").count(), 1);
    assert_eq!(defs.len(), 3, "{defs:?}");
    assert_eq!(get_str(&defs[1], "reason"), Some("proposed"));
    assert_eq!(get_str(&defs[2], "reason"), Some("unused"));
    assert_eq!(rows(&defs[0], "invocations").len(), 2);
    for (tu, flag) in [("m.cpp", "-DALT"), ("b.cpp", "-UALT")] {
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only", flag, "-ivfsoverlay"])
            .arg(root.join("vfs.json"))
            .arg(root.join("src").join(tu))
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn wp468_qualifier_shapes() {
    let (s, p) = fixture(
        "wp468-qualifiers",
        r"namespace legacy {
template<class T> struct SmallVector {};
namespace detail { inline int TakeError(int x){return x;} inline int TakeExpected(int x){return x;} }
namespace Intrinsic { enum ID { IndependentIntrinsics }; }
}
#define V(T) legacy::SmallVector<T>
#define TAKE(x) ::legacy::detail::TakeError(x) + legacy::detail::TakeExpected(x)
#define KIND legacy::Intrinsic::IndependentIntrinsics
V(int) v;
int use(){return TAKE(1)+KIND;}
",
        &[],
    );
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"), "{p}");
    for spelling in [
        "acme::SmallVector",
        "acme::detail::TakeError",
        "acme::detail::TakeExpected",
        "acme::Intrinsic::IndependentIntrinsics",
    ] {
        assert!(p.contains(spelling), "{p}");
    }
}

#[test]
fn wp468_definition_refuted() {
    let tag = "wp468-body-collision";
    let root = test_root(tag);
    let source = r"namespace acme { struct Conflict {}; }
#define DECL(T) namespace legacy { struct Conflict { T field; }; }
DECL(int)
";
    let s = run_with_options(&root, "5", source, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_str(&s, "stop_reason"), Some("base_verified"));
    let gate = rows(&s, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(patch.is_empty(), "{patch}");
    let result = report(&s);
    let [def] = rows(result, "macro_definitions") else { panic!("{result:?}") };
    assert_eq!(get_str(def, "reason"), Some("physical_stay"));
    let at = rows(result, "sites").iter().find(|r| get_u64(r, "lo") == get_u64(def, "lo")).unwrap();
    assert_eq!(get_u64(at, "rung"), Some(0));
    assert_eq!(get_u64(&rows(at, "refutations")[0], "rung"), Some(1));
    assert_eq!(get_u64(result, "judge_rounds"), Some(2));
    let [trial, last] = rows(result, "blame") else { panic!("{result:?}") };
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert_eq!(get_u64(trial, "sites_refuted"), Some(1));
    let [hit] = rows(trial, "refutations") else { panic!("{trial:?}") };
    assert_eq!(get_str(hit, "blame"), Some("edited"));
    assert_eq!(get_str(hit, "reason"), Some("diagnostic"));
    let [pin] = rows(result, "pins") else { panic!("{result:?}") };
    assert_eq!(get_str(pin, "repair"), Some("macro_body"));
    assert_eq!(get_u64(pin, "rung"), Some(1));
    for field in ["path", "lo", "hi"] {
        assert_eq!(hit.get("target").unwrap().get(field), def.get(field));
        assert_eq!(pin.get(field), def.get(field));
    }
    let [step] = rows(result, "replans") else { panic!("{result:?}") };
    assert_eq!(step.get("verify_round"), trial.get("verify_round"));
    assert_eq!(rows(step, "pins"), std::slice::from_ref(pin.get("key").unwrap()));
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

#[test]
fn wp502_definition_pin_gets_a_terminal_comparison_at_the_ceiling() {
    let root = test_root("wp502-definition-limit");
    let source = "namespace acme { struct Conflict {}; }\n#define DECL(T) namespace legacy { struct Conflict { T field; }; }\nDECL(int)\n";
    let s = run_with_options(&root, "1", source, "", &[], &["--site-ladders"]);
    let r = report(&s);
    let [first, last] = rows(r, "blame") else { panic!("{r:?}") };
    assert_eq!(get_str(&s, "stop_reason"), Some("base_verified"), "{r:?}");
    assert_eq!(get_u64(first, "sites_refuted"), Some(1));
    assert_eq!(get_u64(last, "sites_refuted"), Some(0));
    assert_eq!(r.get("terminal_verify_round"), last.get("verify_round"));
    assert_eq!(s.get("overlay"), last.get("overlay"));
    assert_ne!(s.get("overlay"), first.get("overlay"));
    let [pin] = rows(r, "pins") else { panic!("{r:?}") };
    assert_eq!(get_str(pin, "repair"), Some("terminal"));
    assert_eq!(get_str(pin, "refuted_by"), Some("diagnostic"));
    assert_eq!(get_u64(pin, "rung"), Some(1));
    assert_eq!(rows(r, "replans").len(), 1);
    assert_eq!(
        rows(s.get("sides").unwrap(), "stayers"),
        std::slice::from_ref(pin.get("key").unwrap())
    );
    fs::rename(root.join("store"), root.join("stepped")).unwrap();
    let control =
        run_with_options(&root, "1", source, "stay legacy::Conflict\n", &[], &["--site-ladders"]);
    assert_eq!(control.get("sides"), s.get("sides"));
    assert_eq!(get_str(&control, "stop_reason"), Some("base_verified"));
    assert!(rows(report(&control), "pins").is_empty());
    assert_eq!(get_u64(r, "judge_rounds"), Some(1));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp468_qualified_declarator() {
    let (s, p) = fixture(
        "wp468-declarator",
        r"namespace legacy { template<class T> struct Trait; int f(); }
#define DEF(T) template<> struct legacy::Trait<T> {};
DEF(int)
#define FUNCTION() int legacy::f(){return 42;}
FUNCTION()
",
        &[],
    );
    assert!(p.contains("acme::Trait<T>") && p.contains("acme::f()"), "{p} {:?}", report(&s));
}

/// Two outer macros rescan `LLVM_YAML_IS_SEQUENCE_VECTOR_IMPL`. The
/// `static_assert` and one argument already qualify names with the root.
#[test]
fn wp468_real_yaml_shape() {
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
        "wp468-real-yaml",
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
        defs.iter()
            .any(|d| get_str(d, "name") == Some("SEQ_IMPL")
                && get_str(d, "reason") == Some("proposed")),
        "{defs:?}"
    );
    assert!(p.contains("namespace acme"), "{p}\n{defs:?}");
    // The specialisation name is a comparison point on this definition.
    assert!(p.contains("+  namespace acme {") && p.contains("::acme::StringRef"), "{p}");
    let counts = get_field(report(&s), "counts").unwrap();
    let held: Vec<_> = rows(report(&s), "sites")
        .iter()
        .filter(|r| rows(r, "classes").iter().any(|v| v.as_str() == Some("macro_body")))
        .collect();
    assert!(get_field(counts, "macro_body").is_none(), "{counts:?}\n{held:?}\n{p}");
}

/// `LLVM_INSTANTIATE_REGISTRY` defines static members out of line and
/// explicitly instantiates them.
#[test]
fn wp468_real_registry_shape() {
    let header = r"namespace legacy {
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
";
    let (s, p) = fixture(
        "wp468-real-registry",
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
fn wp468_rescan_only_disagreement_is_listed() {
    let header = "#define IMPL(T) namespace legacy { struct T {}; }\n#define OUT(T) IMPL(T)\n";
    let (s, p) = fixture(
        "wp468-rescan-disagree",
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
fn wp468_other_flags_command_disagrees() {
    let root = test_root("wp468-flags-macro");
    let s = wp438_judge::run_configured(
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
fn wp468_begin_end_pair_is_not_a_definition_write() {
    let (s, p) = fixture(
        "wp468-begin-end",
        "#include \"ns.h\"\nNS_BEGIN\nstruct A {};\nNS_END\nint use() { return sizeof(legacy::A); }\n",
        &[("ns.h", "#define NS_BEGIN namespace legacy {\n#define NS_END }\n")],
    );
    assert!(!p.contains("NS_BEGIN namespace acme"), "{p}");
    let defs = rows(report(&s), "macro_definitions");
    assert!(
        !defs
            .iter()
            .any(|d| get_str(d, "name") == Some("NS_BEGIN")
                && get_str(d, "reason") == Some("proposed")),
        "{defs:?}"
    );
}

#[test]
fn wp468_yaml_specialisation_collision_refutes_the_definition() {
    let tag = "wp468-yaml-collision";
    let root = test_root(tag);
    let source = r"namespace acme { namespace yaml {
template<class T> struct Traits;
template<> struct Traits<int> {};
} }
namespace legacy { namespace yaml { template<class T> struct Traits {}; } }
#define IMPL(T) namespace legacy { namespace yaml { template<> struct Traits<T> {}; } }
#define SPEC(T) IMPL(T)
SPEC(int)
";
    let (s, patch) = fixture_at(&root, tag, source, &[]);
    let result = report(&s);
    let def = &rows(result, "macro_definitions")[0];
    // The proposal lives on map zero. Replanning with the whole
    // definition pinned records a physical stay and only the base rung.
    assert_eq!(get_str(&s, "stop_reason"), Some("base_verified"));
    assert_eq!(get_str(def, "reason"), Some("physical_stay"));
    assert_eq!(rows(def, "subjects").len(), 2);
    assert!(patch.is_empty(), "{patch}");
    let held =
        rows(result, "sites").iter().find(|r| get_u64(r, "lo") == get_u64(def, "lo")).unwrap();
    assert_eq!(get_u64(held, "rung"), Some(0));
    assert_eq!(get_u64(held, "candidates"), Some(0));
    assert_eq!(get_u64(&rows(held, "refutations")[0], "rung"), Some(1));
    let [trial, last] = rows(result, "blame") else { panic!() };
    let [collision] = rows(trial, "refutations") else { panic!() };
    assert_eq!(get_str(collision, "blame"), Some("edited"));
    let at = collision.get("target").unwrap();
    for field in ["path", "lo", "hi"] {
        assert_eq!(at.get(field), def.get(field));
    }
    assert!(rows(last, "refutations").is_empty());
    let [replan] = rows(result, "replans") else { panic!() };
    assert_eq!(rows(replan, "pins"), rows(def, "subjects"));
    let pins = rows(result, "pins");
    assert_eq!(pins.len(), 2);
    for pin in pins {
        assert_eq!(get_str(pin, "repair"), Some("macro_body"));
        assert_eq!(get_u64(pin, "rung"), Some(1));
        assert_eq!(get_u64(pin, "lo"), get_u64(def, "lo"));
        assert_eq!(rows(pin, "classes")[0].as_str(), Some("proposed"));
        assert_eq!(pin.get("verify_round"), trial.get("verify_round"));
    }
    wp463_ladders::wp489_stepback::pre_pinned_twin(&root, "5", source, &[], "", &s);
}

#[test]
fn wp468_dependency_primary_keeps_all_expansions() {
    let (s, patch) = fixture(
        "wp468-dependency-primary",
        "#include \"dep/primary.h\"\n#include \"defs.h\"\nSPEC(int)\nSPEC(long)\n",
        &[
            (
                "dep/primary.h",
                "namespace legacy { namespace yaml { template<class T> struct Traits {}; } }\n",
            ),
            (
                "defs.h",
                "#define SPEC(T) namespace legacy { namespace yaml { template<> struct Traits<T> {}; } }\n",
            ),
        ],
    );
    let result = report(&s);
    let def = &rows(result, "macro_definitions")[0];
    assert_eq!(get_str(def, "reason"), Some("physical_stay"), "{result:?}");
    assert_eq!(get_u64(def, "owned_entities"), Some(2));
    assert_eq!(rows(def, "subjects").len(), 3);
    assert!(patch.is_empty(), "{patch}");
    assert!(rows(result, "pins").is_empty());
}

#[test]
fn wp502_unused_definition_is_no_comparison_claim() {
    // The token exists in the survey, but no declaration ever used it.
    // An identity image without a claimed file cannot be judged.
    let root = test_root("wp502-unused");
    let source = "#define DECL(T) namespace legacy { struct T {}; }\nint outside;\n";
    let s = run_with_options(&root, "5", source, "", &[], &["--site-ladders"]);
    let r = report(&s);
    let [def] = rows(r, "macro_definitions") else { panic!("{r:?}") };
    assert_eq!(get_str(def, "reason"), Some("unused"));
    assert_eq!(get_str(&s, "stop_reason"), Some("pass_abandoned"));
    assert_eq!(s.get("overlay"), Some(&Value::Null));
    assert_eq!(get_u64(r, "judge_rounds"), Some(0));
    assert!(rows(r, "blame").is_empty());
    assert!(rows(r, "pins").is_empty());
}
