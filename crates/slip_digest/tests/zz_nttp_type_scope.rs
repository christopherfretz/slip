//! Review probe (WP-338): scope of the image-wide `substitution/kind`
//! refusal for committed `NttpType` keys. An NTTP whose type binds no name
//! by lookup (plain `T`, `auto`, `decltype(sizeof(T))`) should not commit a
//! key, so its image must stay free of the refusal. The p11 shape (ADL in
//! the NTTP type) is the positive control: it must commit keys and refuse.

use slip_digest::{Detail, Input, Options, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::SubstKind;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

/// (NttpType keys committed by Kiln, `digest.substitution.unread.nttp_type`,
/// indeterminate causes).
fn scope(src: &str) -> (usize, u64, Vec<String>) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let rules = RuleTable::empty();
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}\n{src}", p.diagnostics);
        let ast = p.ast;
        let keys =
            ast.written_refs.subst_keys().filter(|(_, k)| k.kind == SubstKind::NttpType).count();
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let out = digest(&input, &opts);
        let unread = out
            .counters
            .iter()
            .find(|c| c.name == "digest.substitution.unread.nttp_type")
            .map_or(0, |c| c.value);
        let causes = out.causes.iter().map(|(_, c)| format!("{c:?}")).collect();
        (keys, unread, causes)
    })
    .expect("parsed")
}

#[test]
fn zz_wp338_nttp_type_key_scope() {
    let plain = [
        (
            "integral_constant",
            "template<class T, T v> struct IC { static constexpr T value = v; };\n\
            IC<int, 1> a; IC<bool, true> b; IC<char, 'x'> c;",
        ),
        (
            "auto_nttp",
            "template<auto V> struct A { static constexpr auto v = V; }; A<1> a; A<'c'> b;",
        ),
        ("sizeof_type", "template<class T, decltype(sizeof(T)) N> struct Q {}; Q<int, 4> q;"),
        (
            "fn_template",
            "template<class T, T v> constexpr T get() { return v; }\n\
            int x = get<int, 2>();",
        ),
    ];
    let mut report = Vec::new();
    for (name, src) in plain {
        let (keys, unread, causes) = scope(src);
        report.push(format!("{name}: keys={keys} unread={unread} causes={causes:?}"));
    }
    // Informational: a member type named through T binds by lookup.
    let member = scope(
        "struct S { using X = int; };\n\
        template<class T, typename T::X N> struct P {}; P<S, 3> p;",
    );
    println!("member_type (info): {member:?}");
    let p11 = "struct Base0 {};\ntemplate <class T> T mk();\n\
        namespace n1 { struct A : Base0 {}; int f(Base0); }\n\
        template <class T, decltype(f(mk<T>())) N> struct NT {};\nNT<n1::A, 0> a;";
    let (keys, unread, causes) = scope(p11);
    let control = format!("p11_control: keys={keys} unread={unread} causes={causes:?}");
    println!("{}\n{control}", report.join("\n"));
    assert!(keys > 0 && unread > 0, "control must commit and refuse: {control}");
    for line in &report {
        assert!(line.contains("unread=0 causes=[]"), "plain NTTP type refused: {line}");
    }
}
