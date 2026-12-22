//! Review probe: a route on a member-access qualifier with a dependent base is
//! no evidence that a created using-declaration is used.
use super::*;

const NAME: &str = "struct Name { int m(); static const int v = 1; };";

/// The verdict for `legacy::Name` moved to `acme`, `using ::acme::Name;` created in
/// `legacy`, and `body` left there as its only possible reader.
fn verdict(tag: &str, body: &str, rest: &str, kept: &str) -> (String, usize) {
    let f = Fixture::new(&format!("zz-wp557-{tag}"));
    let user = format!("namespace legacy {{ {body} }}\n{rest}");
    f.write("s/m.cpp", &format!("namespace legacy {{ {NAME} }}\n{user}"));
    f.write(
        "post/m.cpp",
        &format!("namespace acme {{ {NAME} }}\nnamespace legacy {{ using ::acme::Name; }}\n{user}"),
    );
    f.db(&["m.cpp"]);
    let plan = f.parse();
    f.write(
        "move.txt",
        &format!(
            "relocate legacy => :: acme\nkept {kept}\n\
             created legacy::<using ::acme::Name>\ncreated legacy::<shadow acme::Name>\n"
        ),
    );
    let mut dirs = Vec::new();
    let mut args = image(&f, &mut dirs);
    let mut options = args.clone();
    options.extend(["--owned", "s"]);
    let declared = declare(&f, &plan, "move.txt", &options);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl"]);
    let (_, report) = f.verify_report(&plan, &args);
    let stale = get(&report, "agreement.stale").as_array().unwrap().len();
    (str_at(&report, "verdict").to_owned(), stale)
}

/// Control: a plain qualifier selects the import.
#[test]
fn zz_wp557_plain_qualifier_uses_the_import() {
    let got = verdict("plain", "inline int g() { return Name::v; }", "", "legacy::g()");
    assert_eq!(got, ("verified".to_owned(), 0));
}

/// `Name` in `this->Name::m()` is looked up in `T` at instantiation. The class
/// compiles without the import, and `D<Y>::g()` compiles only without it.
#[test]
fn zz_wp557_dependent_member_qualifier_is_no_use_of_the_import() {
    let body = "template <class T> struct D : T { int g() { return this->Name::m(); } };";
    let rest = "struct R { int m() { return 9; } };\nstruct Y : R { using Name = R; };\n\
                int k(legacy::D<Y>) { return 0; }\n";
    let got = verdict("member", body, rest, "legacy::D");
    assert_eq!(got, ("not_verified".to_owned(), 1));
}
