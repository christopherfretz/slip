//! Review 224 probes (not for merge): `classify_name` on display names and
//! policy targets. Prints each name's class; the assertions are the
//! reviewer's expectation of the right class.

use slip_model::migrate::{Policy, classify_name, normalise_signature};

fn show(name: &str) -> (bool, Option<String>, bool) {
    let norm = normalise_signature(name);
    let p = classify_name(&norm);
    let base = p.param_list_start.map(|i| norm[..i].to_owned());
    eprintln!(
        "{name:<70} norm={norm:<60} full={} base={base:?} targs={}",
        p.is_full_name(),
        p.has_template_args
    );
    (p.is_full_name(), base, p.has_template_args)
}

#[test]
fn zz_review224_classify_table() {
    // (name, want full, want base before the parameter list)
    let rows: &[(&str, bool, Option<&str>)] = &[
        ("legacy::operator()<int>(int)", true, Some("legacy::operator()<int>")),
        ("legacy::operator< <legacy::X>(legacy::X, legacy::X)", true, Some("legacy::operator<<legacy::X>")),
        ("legacy::S::operator legacy::TS<int>()", true, Some("legacy::S::operator legacy::TS<int>")),
        ("legacy::S::operator legacy::TS<int>() const", true, Some("legacy::S::operator legacy::TS<int>")),
        ("legacy::operator\"\"_x(const char *)", true, Some("legacy::operator\"\"_x")),
        ("legacy::operator\"\" _x(unsigned long long)", true, Some("legacy::operator\"\"_x")),
        ("legacy::operator\"\"_x<'1', '2'>()", true, Some("legacy::operator\"\"_x<'1','2'>")),
        ("legacy::(lambda)", false, None),
        ("legacy::f()::(lambda)", true, Some("legacy::f")),
        ("legacy::store<legacy::(lambda)>", true, None),
        ("legacy::(anonymous namespace)::(anonymous namespace)::f", false, None),
        ("legacy::(anonymous namespace)::(anonymous namespace)::f(int)", true, Some("legacy::(anonymous namespace)::(anonymous namespace)::f")),
        ("legacy::TS<decltype(legacy::mk1())>", true, None),
        ("legacy::f<decltype(nullptr)>(int)", true, Some("legacy::f<decltype(nullptr)>")),
        ("legacy::(anonymous struct 1)", false, None),
        ("legacy::(object of (anonymous union 1))", false, None),
        ("legacy::S::operator void (*)()()", true, Some("legacy::S::operator void(*)()")),
        ("legacy::S::operator int *()", true, Some("legacy::S::operator int*")),
        ("legacy::operator,(legacy::A, legacy::A)", true, Some("legacy::operator,")),
        ("legacy::operator co_await(legacy::A)", true, Some("legacy::operator co_await")),
        ("legacy::operator new[](unsigned long)", true, Some("legacy::operator new[]")),
        ("legacy::operator>(legacy::A, legacy::A)", true, Some("legacy::operator>")),
        ("legacy::operator> <int>(legacy::A, legacy::A)", true, Some("legacy::operator><int>")),
        ("legacy::operator>> <int>(legacy::A, legacy::A)", true, Some("legacy::operator>><int>")),
        ("legacy::operator<= <int>(legacy::A, legacy::A)", true, Some("legacy::operator<=<int>")),
        ("legacy::operator- <-1>(legacy::A, legacy::A)", true, Some("legacy::operator-<-1>")),
        ("legacy::operator<=> <int>(legacy::A, legacy::A)", true, Some("legacy::operator<=><int>")),
        // `operator<` specialised on a type whose name starts with `(`: a global
        // unnamed-namespace class, a global closure, a global unnamed class.
        ("legacy::operator< <(anonymous namespace)::X>((anonymous namespace)::X, (anonymous namespace)::X)", true, Some("legacy::operator<<(anonymous namespace)::X>")),
        ("legacy::operator< <(lambda)>((lambda), (lambda))", true, Some("legacy::operator<<(lambda)>")),
        ("legacy::operator< <(anonymous struct 1)>(int)", true, Some("legacy::operator<<(anonymous struct 1)>")),
        // `operator<` as a template argument value.
        ("legacy::call<&legacy::operator<>(int)", true, Some("legacy::call<&legacy::operator<>")),
        ("legacy::call<&legacy::operator>>(int)", true, Some("legacy::call<&legacy::operator>>")),
        ("legacy::TS<'<'>", true, None),
        ("legacy::f<'('>(int)", true, Some("legacy::f<'('>")),
        ("legacy::f<')'>(int)", true, Some("legacy::f<')'>")),
        ("legacy::f(int)::L::g(double)", true, Some("legacy::f")),
        ("legacy::x (name-independent 2)", false, None),
        ("legacy::A<(1 > 2)>", true, None),
        ("legacy::TS<int(int)>", true, None),
    ];
    let mut wrong = Vec::new();
    for &(name, want_full, want_base) in rows {
        let (full, base, _) = show(name);
        let want_base = want_base.map(normalise_signature);
        if full != want_full || base != want_base {
            wrong.push(format!("{name}: got full={full} base={base:?}; want full={want_full} base={want_base:?}"));
        }
    }
    for w in &wrong {
        eprintln!("WRONG {w}");
    }
    assert!(wrong.is_empty(), "{} misclassified:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn zz_review224_key_forms() {
    let k = "ab".repeat(32);
    let cases: Vec<(String, bool)> = vec![
        (format!("stay @{k}\n"), true),
        (format!("moves @{k}\n"), true),
        (format!("stay @{}\n", &k[..63]), false),
        (format!("stay @{k}a\n"), false),
        (format!("stay @{}\n", k.to_uppercase()), false),
        (format!("stay ::@{k}\n"), false),
        (format!("stay :: @{k}\n"), false),
        (format!("adl-hook @{k}\n"), false),
        (format!("stay @ {k}\n"), false),
        (format!("stay @{}\n", &k[..16]), false),
        (format!("stay @{k} # comment\n"), true),
        (format!("stay @{k}\nmoves @{k}\n"), true),
        (format!("stay @{k}\nstay @{k}\n"), false),
        ("stay legacy::@abc\n".to_owned(), true),
        ("stay legacy::TS<int *>\n".to_owned(), true),
        ("stay legacy::operator*\n".to_owned(), true),
        ("stay legacy::f(int)::*\n".to_owned(), false),
        ("stay legacy::S::operator int*\n".to_owned(), true),
        ("stay legacy::S::operator int*::*\n".to_owned(), true),
    ];
    let mut wrong = Vec::new();
    for (text, ok) in &cases {
        let r = Policy::parse(text);
        eprintln!("{:?} -> {:?}", text, r.as_ref().map(|p| p.to_string()));
        if r.is_ok() != *ok {
            wrong.push(format!("{text:?}: {r:?}"));
        }
        if let Ok(p) = &r {
            assert_eq!(Policy::parse(&p.to_string()).as_ref(), Ok(p), "round trip {text:?}");
            assert!(p.validate().is_ok(), "validate {text:?}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
