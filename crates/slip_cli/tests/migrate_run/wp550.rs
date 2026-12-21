//! Decisions are made on all readers of the actual overlay.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn imports(n: usize, harm: bool) {
    let root = test_root(&format!("wp550-imports-{n}-{harm}"));
    let mut source = String::new();
    let mut independent = String::new();
    let mut files = Vec::new();
    for i in 0..n {
        let name = format!("def{i}.h");
        let header = format!(
            "namespace acme {{ int Name{i}(double); }}\nnamespace legacy {{ inline int Name{i}(int){{return 1;}} }}\nnamespace legacy {{ inline int other{i}(){{return 4;}} }}\nnamespace legacy {{ int extra{i}(); }}\n#define USE{i}(acme) legacy::Name{i}(42)\n"
        );
        let body = if i == 0 { &mut source } else { &mut independent };
        writeln!(body, "#include \"{name}\"\nint value{i}=USE{i}(arg);").unwrap();
        files.push((name, header));
    }
    if n > 1 {
        files.push(("others.cpp".to_owned(), independent));
    }
    files.push(("third.cpp".to_owned(),if harm {"#include \"def0.h\"\nint Name0(double); using namespace legacy; int result=Name0(0.4);\n"}else{"#include \"def0.h\"\nint reader();\n"}.to_owned()));
    files.push(("alone.cpp".to_owned(), "int alone();\n".to_owned()));
    let refs: Vec<_> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let result = run_with_options(
        &root,
        "40",
        &source,
        "stay legacy::other0\n",
        &refs,
        &["--judged-control"],
    );
    let ladder = report(&result);
    let control = ladder.get("judged_control").unwrap();
    let bytes = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert!(rows(ladder, "pins").is_empty());
    if harm {
        assert!(!bytes.contains("using ::acme::Name0;"));
        assert_eq!(get_u64(control, "judgments"), Some(if n == 1 { 3 } else { 4 }));
        let reader = rows(&result, "units")
            .iter()
            .find(|u| get_str(u, "main_path").unwrap().ends_with("third.cpp"))
            .unwrap();
        let trial = &rows(&rows(control, "generations")[0], "trials")[0];
        assert_eq!(rows(trial, "regressed"), std::slice::from_ref(reader.get("observer").unwrap()));
        assert_eq!(rows(ladder, "aliases").len(), n - 1);
    } else {
        assert_eq!(get_u64(control, "judgments"), Some(2));
        assert_eq!(rows(ladder, "aliases").len(), n);
    }
}
#[test]
fn wp550_include_only_reader_keeps_a_safe_import() {
    imports(1, false);
}
#[test]
fn wp550_regression_in_an_include_only_reader_refutes_the_import() {
    imports(1, true);
}
#[test]
fn wp550_twenty_six_imports_take_two_judgments() {
    imports(26, false);
}
#[test]
fn wp550_one_of_twenty_six_harms_a_reader() {
    imports(26, true);
}
