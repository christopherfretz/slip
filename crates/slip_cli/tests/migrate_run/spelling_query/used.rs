//! WP-987, `spec/landed/migrate/WP-987.md`: `--spelling-query use`. The control
//! writes what the front end offers at a refuted name, and the next judgment decides.
use super::*;

const USE: [&str; 2] = ["--spelling-query", "use"];

#[test]
fn zz_probe() {
    let programs: &[(&str, &[(&str, &str)])] = &[
        ("word", &[("m.cpp", r#"namespace { int helper(int) { return 0; } }
int helper(const char *);
int helper(char *, int);
namespace acme { int helper(char *); int helper(int, int); }
namespace legacy { int use() { return helper(1); } }
"#)]),
        ("word-type", &[("m.cpp", r#"namespace { struct T { int v; }; }
namespace lib { struct T { int v; }; }
namespace acme { using lib::T; int T(int); }
namespace legacy { int use() { return T{1}.v; } }
"#)]),
        ("macro", &[("m.cpp", r#"int f(int);
namespace acme { int f(int); }
#define CALL f(1)
namespace other { int a() { return CALL; } }
namespace legacy { int b() { return CALL; } }
"#)]),
        ("macro-one", &[("m.cpp", r#"int f(int);
namespace acme { int f(int); }
#define CALL(x) (f(1) + x)
namespace legacy { int b() { return CALL(1) + CALL(2); } }
"#)]),
        ("macro-type", &[("m.cpp", r#"struct T { int v; };
namespace acme { struct T { int v; }; }
#define MAKE T{1}
namespace other { int a() { return MAKE.v; } }
namespace legacy { int b() { return MAKE.v; } }
"#)]),
        ("argument", &[("m.cpp", r#"int f(int);
namespace acme { int f(int); }
#define ID(x) x
namespace legacy { int b() { return ID(f(1)); } }
"#)]),
    ];
    for (tag, files) in programs {
        let root = test_root(&format!("wp987-probe-{tag}"));
        let rounds = root.join("rounds");
        let options = [&USE[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
        let ran = run_in(&root, files, &options);
        eprintln!("=== {tag}: {} images {}\n{}", ran.code, ran.images.len(), ran.patch);
        let query = get_field(&ran.summary, "spelling_query").unwrap();
        eprintln!("{}", json::write_compact(query).unwrap());
        for image in &ran.images {
            for name in &image.shard.spelling_answers.as_ref().unwrap().names {
                eprintln!("  {} {:?}", name.name, name.answer);
            }
        }
        if ran.code != 0 {
            eprintln!("{}", ran.out);
            if let Ok(list) = fs::read_to_string(rounds.join("conflicts.json")) {
                eprintln!("{list}");
            }
        }
    }
}
