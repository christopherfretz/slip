//! Which qualifiers show that a created using-declaration is used. The first
//! name of a member access on a dependent object is looked up in the object's
//! class at instantiation, so the route its definition finds shows nothing.
use slip_exec::store::{Access, Store};

use super::wp504_ctor_errors::wp504_overlay;
use super::*;

const DEFS: &str = "struct Name { int m(); static const int v = 1; }; \
                    template <class T> struct Box { int m(); };";

/// The verdict and the stale direct count of `legacy` moved to `acme`, with
/// `using ::acme::<name>;` left in `legacy` and `body` there as its reader.
/// The tree form and the overlay form walk the post-image separately, so both
/// are run and must agree.
fn verdict(tag: &str, name: &str, body: &str, rest: &str, kept: &str) -> (String, u64) {
    let f = Fixture::new(&format!("wp557-{tag}"));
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
    let tree = outcome(&f, &plan, &args);
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let (overlay, _) = wp504_overlay::publish(&store, &path, &pre, &post);
    drop(store);
    let overlay = overlay.to_string();
    assert_eq!(outcome(&f, &plan, &["--overlay", &overlay, "--declared", "d.decl"]), tree, "{tag}");
    tree
}

fn outcome(f: &Fixture, plan: &str, args: &[&str]) -> (String, u64) {
    let (_, report) = f.verify_report(plan, args);
    let stale = get(&report, "agreement.stale").as_array().unwrap();
    let direct = stale.iter().map(|row| u64_at(row, "direct")).sum();
    (str_at(&report, "verdict").to_owned(), direct)
}

const OWN_NAME: &str = "struct R { int m() { return 9; } }; struct Y : R { using Name = R; }; \
                        int k(legacy::D<Y>) { return 0; }";

/// An ordinary qualifier finds the class through the import.
#[test]
fn wp557_plain_qualifier_uses_the_import() {
    let got = verdict("plain", "Name", "inline int g() { return Name::v; }", "", "legacy::g()");
    assert_eq!(got, ("verified".to_owned(), 0));
}

/// In `t.legacy::Name::m()` the qualifier `legacy` says where `Name` is found.
#[test]
fn wp557_name_after_a_namespace_in_a_member_access_uses_the_import() {
    let body = "template <class T> struct D { int g(T t) { return t.legacy::Name::m(); } };";
    let got = verdict("namespace", "Name", body, "", "legacy::D");
    assert_eq!(got, ("verified".to_owned(), 0));
}

/// `Name` is looked up in `T`'s class. The file compiles without the import,
/// and `D<Y>::g()` compiles only without it.
#[test]
fn wp557_dependent_member_qualifier_is_no_use_of_the_import() {
    for (tag, name, body) in [
        (
            "member",
            "Name",
            "template <class T> struct D : T { int g() { return this->Name::m(); } };",
        ),
        (
            "member-template",
            "Box",
            "template <class T> struct D : T { int g() { return this->template Box<T>::m(); } };",
        ),
    ] {
        let got = verdict(tag, name, body, OWN_NAME, "legacy::D");
        assert_eq!(got, ("not_verified".to_owned(), 2), "{tag}");
    }
}

/// Another use of the import is evidence beside such a qualifier, in either order.
#[test]
fn wp557_dependent_member_qualifier_does_not_hide_another_use() {
    let member = "int g() { return this->Name::m(); }";
    let plain = "int h() { return Name::v; }";
    for (tag, first, second) in [("before", plain, member), ("after", member, plain)] {
        let body = format!("template <class T> struct D : T {{ {first} {second} }};");
        let got = verdict(tag, "Name", &body, OWN_NAME, "legacy::D");
        assert_eq!(got, ("verified".to_owned(), 0), "{tag}");
    }
}
