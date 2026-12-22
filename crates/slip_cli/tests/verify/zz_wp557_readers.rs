//! Probe: which readers of a created using-declaration count as its use.
use super::*;

const DEFS: &str = "struct Name { int m(); static const int v = 1; }; struct S { int m(); }; \
                    using Al = S;";

/// The verdict and the stale direct count of `legacy` moved to `acme`, with
/// `using ::acme::<name>;` left in `legacy` and `body` there as its reader.
fn verdict(tag: &str, name: &str, body: &str, rest: &str, kept: &str) -> (String, u64) {
    let f = Fixture::new(&format!("zz557-{tag}"));
    let user = format!("namespace legacy {{ {body} }}\n{rest}\n");
    let pre = format!("namespace legacy {{ {DEFS} }}\n{user}");
    let post = format!(
        "namespace acme {{ {DEFS} }}\nnamespace legacy {{ using ::acme::{name}; }}\n{user}"
    );
    let path = f.write("s/m.cpp", &pre);
    f.write("post/m.cpp", &post);
    f.db(&["m.cpp"]);
    let plan = f.parse();
    f.write(
        "move.txt",
        &format!(
            "relocate legacy => :: acme\nkept {kept}\n\
             created legacy::<using ::acme::{name}>\ncreated legacy::<shadow acme::{name}>\n"
        ),
    );
    let mut dirs = Vec::new();
    let mut args = image(&f, &mut dirs);
    let mut options = args.clone();
    options.extend(["--owned", "s"]);
    let declared = declare(&f, &plan, "move.txt", &options);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl"]);
    outcome(&f, &plan, &args)
}

fn outcome(f: &Fixture, plan: &str, args: &[&str]) -> (String, u64) {
    let (_, report) = f.verify_report(plan, args);
    let stale = get(&report, "agreement.stale").as_array().unwrap();
    let direct = stale.iter().map(|row| u64_at(row, "direct")).sum();
    (str_at(&report, "verdict").to_owned(), direct)
}

/// `Name::m()` without an object in a class with a dependent base: an ordinary
/// qualifier, looked up where it is written. No compiler takes the file
/// without the import.
#[test]
fn zz_wp557_implicit_member_call_uses_the_import() {
    let body = "template <class T> struct D : T { int g() { return Name::m(); } };";
    let got = verdict("implicit", "Name", body, "", "legacy::D");
    assert_eq!(got, ("verified".to_owned(), 0));
}

/// The same reader as a control: a static member needs no object.
#[test]
fn zz_wp557_static_member_in_the_same_class_uses_the_import() {
    let body = "template <class T> struct D : T { int g() { return Name::v; } };";
    let got = verdict("static", "Name", body, "", "legacy::D");
    assert_eq!(got, ("verified".to_owned(), 0));
}

/// A plain destructor name on a dependent object is looked up from the
/// expression too. `427657330` verifies the plan; clang refuses the file
/// without the import.
#[test]
fn zz_wp557_plain_destructor_name_uses_the_import() {
    let body = "template <class T> struct D { void g(T *x) { x->~Name(); } };";
    let got = verdict("dtor", "Name", body, "", "legacy::D");
    assert_eq!(got, ("verified".to_owned(), 0));
}

#[test]
fn zz_wp557_alias_destructor_name_uses_the_import() {
    let body = "template <class T> struct D { void g(T &x) { x.~Al(); } };";
    let got = verdict("dtor-alias", "Al", body, "", "legacy::D");
    assert_eq!(got, ("verified".to_owned(), 0));
}

/// Kiln answers `NotNamespaceMember` for the use of an imported scoped
/// enumerator, so only the exact reason `DependentMemberQualifier` may take
/// the evidence away. It passes at `4050a532a` and fails when `may_bypass`
/// takes any error.
#[test]
fn zz_wp557_scoped_enumerator_import_is_used() {
    let f = Fixture::new("zz557-enumerator");
    let source = |ns: &str, import: &str, name: &str| {
        format!(
            "namespace {ns} {{ enum class EC {{ x }}; }}\n\
             namespace legacy {{ {import} int g() {{ return int({name}); }} }}\n"
        )
    };
    f.write("s/m.cpp", &source("legacy", "", "EC::x"));
    f.write("post/m.cpp", &source("acme", "using ::acme::EC::x;", "x"));
    f.db(&["m.cpp"]);
    let plan = f.parse();
    f.write(
        "move.txt",
        "relocate legacy => :: acme\nkept legacy::g()\n\
         created legacy::<using ::acme::EC::x>\ncreated legacy::<shadow acme::EC::x>\n",
    );
    let mut dirs = Vec::new();
    let mut args = image(&f, &mut dirs);
    let mut options = args.clone();
    options.extend(["--owned", "s"]);
    let declared = declare(&f, &plan, "move.txt", &options);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl"]);
    assert_eq!(outcome(&f, &plan, &args), ("verified".to_owned(), 0));
}
