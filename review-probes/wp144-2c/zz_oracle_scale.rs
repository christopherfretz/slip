//! zz_ probe (PR 2c review): cost of `key_agreement`'s counterfactual oracle
//! against the number of aborted entities. Untracked; deleted at the end.
use slip_digest::Input;
use slip_digest::records::{key_agreement, records};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use std::fmt::Write as _;

fn run(n: usize) {
    let mut src = String::from("namespace other { int y() { return 1; } }\n");
    let mut rules = Vec::new();
    for i in 1..=n {
        writeln!(src, "namespace acme_{i} {{\n template <class T> auto f{i}(T t) -> decltype([] {{ return {i}; }}(), t.size());\n int g{i}() {{ return {i}; }}\n}}").unwrap();
        rules.push(Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(format!("acme_{i}").into_bytes()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(format!("legacy_{i}").into_bytes()),
        });
    }
    let table = RuleTable::new(rules).unwrap();
    let files = [("main.cpp", src.as_str())];
    let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    slip_kiln::snippet::parse(&snippet, |p| {
        let (ast, sm) = (p.ast, p.sm);
        let paths: Vec<Vec<u8>> = sm.file_ids().map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default()).collect();
        std::thread::scope(|scope| {
            std::thread::Builder::new().stack_size(slip_digest::STACK_SIZE).spawn_scoped(scope, || {
                let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
                let input = Input { ast, sm, subject_path: &path };
                let plain = records(&input, &RuleTable::empty(), slip_digest::ReadOnly::EVERY_FILE, &[], &[]).unwrap();
                let y = plain.iter().find(|r| r.name == "other::y()").unwrap().id;
                let existing = [y];
                let t0 = std::time::Instant::now();
                let _ = key_agreement(&input, &RuleTable::empty(), slip_digest::ReadOnly::NO_FILE, &existing, &[]);
                let t_plain = t0.elapsed();
                let t1 = std::time::Instant::now();
                let r = key_agreement(&input, &table, slip_digest::ReadOnly::NO_FILE, &existing, &[]);
                eprintln!("ZZSCALE n={n} key_agreement={:?} (no-rule baseline {:?}) ok={}", t1.elapsed(), t_plain, r.is_ok());
            }).unwrap().join().unwrap();
        });
    }).expect("parses");
}

#[test]
fn zz_oracle_scale() {
    for n in [8, 16, 32, 64, 128] {
        run(n);
    }
}
