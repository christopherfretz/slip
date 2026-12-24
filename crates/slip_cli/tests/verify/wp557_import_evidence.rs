//! Which qualifiers show that a created using-declaration is used. The first
//! name of a member access on a dependent object is looked up in the object's
//! class at instantiation, so the route its definition finds shows nothing.
use slip_exec::store::{Access, Store};

use super::wp504_ctor_errors::wp504_overlay;
use super::*;

const DEFS: &str = "struct Name { int m(); static int s(); static const int v = 1; }; \
                    template <class T> struct Box { int m(); }; struct S { int m(); }; \
                    using Al = S;";

/// The verdict and the stale direct count of `legacy` moved to `acme`, with
/// `using ::acme::<name>;` left in `legacy` and `body` there as its reader.
/// The tree form and the overlay form walk the post-image separately, so both
/// are run and must agree.
fn verdict(tag: &str, name: &str, body: &str, rest: &str, kept: &str) -> (String, u64) {
    verdict_with(tag, name, body, (rest, rest), kept)
}

/// As `verdict`, with the text after the reader for each side.
fn verdict_with(
    tag: &str,
    name: &str,
    body: &str,
    rest: (&str, &str),
    kept: &str,
) -> (String, u64) {
    verdict_at("c++17", tag, name, body, rest, kept)
}

/// As `verdict_with`, at `standard`.
fn verdict_at(
    standard: &str,
    tag: &str,
    name: &str,
    body: &str,
    (pre_rest, post_rest): (&str, &str),
    kept: &str,
) -> (String, u64) {
    let f = Fixture::new(&format!("wp557-{tag}"));
    let user = format!("namespace legacy {{ {body} }}\n");
    let pre = format!("namespace legacy {{ {DEFS} }}\n{user}{pre_rest}\n");
    let post = format!(
        "namespace acme {{ {DEFS} }}\nnamespace legacy {{ using ::acme::{name}; }}\n\
         {user}{post_rest}\n"
    );
    let path = f.write("s/m.cpp", &pre);
    f.write("post/m.cpp", &post);
    f.db(&["m.cpp"]);
    let commands = std::fs::read_to_string(f.path("cdb.json")).unwrap();
    f.write("cdb.json", &commands.replace("-std=c++17", &format!("-std={standard}")));
    let plan = f.parse();
    f.write(
        "move.txt",
        &format!(
            "relocate legacy => :: acme\nkept {kept}\n\
             created legacy::<using ::acme::{name}>\ncreated legacy::<shadow acme::{name}>\n"
        ),
    );
    both_forms(&f, &plan, &path, &pre, &post)
}

/// The outcome of `move.txt` through the tree form, which the overlay form must repeat.
fn both_forms(f: &Fixture, plan: &str, path: &Path, pre: &str, post: &str) -> (String, u64) {
    let mut dirs = Vec::new();
    let mut args = image(f, &mut dirs);
    let mut options = args.clone();
    options.extend(["--owned", "s"]);
    let declared = declare(f, plan, "move.txt", &options);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl"]);
    let tree = outcome(f, plan, &args);
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let (overlay, _) = wp504_overlay::publish(&store, path, pre, post);
    drop(store);
    let overlay = overlay.to_string();
    assert_eq!(outcome(f, plan, &["--overlay", &overlay, "--declared", "d.decl"]), tree);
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

/// Limit (`spec/verify.md` §9.2). `t.legacy::Name::m()` finds the class through the
/// import, and no compiler takes the file without it. But `legacy` is searched in the
/// class of `t` first, at instantiation, and a class with a member `legacy` of its own
/// never comes to the import. Kiln records no route for the names of such a qualifier
/// since WP-5523, so nothing shows the use, and verify reports the used import as
/// stale. Kiln's WP-5661 is to give the rows at instantiation. With the pin that has
/// them the answer is `verified` and 0.
#[test]
fn wp557_name_after_a_namespace_in_a_member_access_is_reported_stale() {
    for standard in ["c++17", "c++20", "c++23"] {
        for (tag, access) in [("dot", "t."), ("arrow", "(&t)->")] {
            let body = format!(
                "template <class T> struct D {{ int g(T t) {{ \
                 return {access}legacy::Name::m(); }} }};"
            );
            let tag = format!("namespace-{tag}-{standard}");
            let got = verdict_at(standard, &tag, "Name", &body, ("", ""), "legacy::D");
            assert_eq!(got, ("not_verified".to_owned(), 2), "{tag}");
        }
    }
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

/// Limit (`docs/requests/kiln-workarounds.md` row 122). `Name::m()` in a class
/// with a dependent base may call a member of an implicit `this`. `Name` is
/// looked up where it is written, and no compiler takes the file without the
/// import, but Kiln answers `DependentMemberQualifier` as for `this->Name::m()`.
/// A name that needs no object keeps its evidence.
#[test]
fn wp557_qualifier_of_an_implicit_member_access_is_reported_stale() {
    for (tag, value, want) in [
        ("implicit-function", "Name::m()", ("not_verified", 2)),
        ("implicit-static", "Name::s()", ("verified", 0)),
        ("implicit-value", "Name::v", ("verified", 0)),
    ] {
        let body = format!("template <class T> struct D : T {{ int g() {{ return {value}; }} }};");
        let (verdict, stale) = verdict(tag, "Name", &body, "", "legacy::D");
        assert_eq!((verdict.as_str(), stale), want, "{tag}");
    }
}

/// Limit (the same row). Kiln records no route for a destructor name on a
/// dependent object, so nothing shows that it uses the import. An alias is
/// needed when the template is instantiated.
#[test]
fn wp557_destructor_name_on_a_dependent_object_is_reported_stale() {
    for (tag, name, call, rest) in [
        ("destructor", "Name", "x->~Name()", ""),
        ("destructor-alias", "Al", "x->~Al()", "template struct legacy::D<acme::S>;"),
    ] {
        let body = format!("template <class T> struct D {{ void g(T *x) {{ {call}; }} }};");
        let pre_rest = rest.replace("acme::", "legacy::");
        let got = verdict_with(tag, name, &body, (&pre_rest, rest), "legacy::D");
        assert_eq!(got, ("not_verified".to_owned(), 2), "{tag}");
    }
}

/// Only the answer `DependentMemberQualifier` takes the evidence away. Kiln
/// refuses to respell an imported scoped enumerator for another reason, and
/// its use is a use.
#[test]
fn wp557_imported_scoped_enumerator_is_used() {
    let f = Fixture::new("wp557-enumerator");
    let source = |ns: &str, import: &str, name: &str| {
        format!(
            "namespace {ns} {{ enum class EC {{ x }}; }}\n\
             namespace legacy {{ {import} int g() {{ return int({name}); }} }}\n"
        )
    };
    let (pre, post) = (source("legacy", "", "EC::x"), source("acme", "using ::acme::EC::x;", "x"));
    let path = f.write("s/m.cpp", &pre);
    f.write("post/m.cpp", &post);
    f.db(&["m.cpp"]);
    let plan = f.parse();
    f.write(
        "move.txt",
        "relocate legacy => :: acme\nkept legacy::g()\n\
         created legacy::<using ::acme::EC::x>\ncreated legacy::<shadow acme::EC::x>\n",
    );
    assert_eq!(both_forms(&f, &plan, &path, &pre, &post), ("verified".to_owned(), 0));
}

/// Why a used import that is reported stale must not simply be deleted. The
/// dependency keeps the old namespace with a using-directive to `other`, and the
/// object's class has both classes named `Base` as bases. With the import the
/// program returns 4, as before the move. Without it `x.legacy::In::Base::m()`
/// finds `other::Base` with no diagnostic, and the program returns 5.
///
/// The first answer is the limit above: at the pin with Kiln's WP-5661 it is
/// `verified` and 0. The second is right and stays: verify finds the changed call.
#[test]
fn wp630_deleting_the_stale_import_can_change_a_value() {
    let dep = "namespace other { struct Base { int m() { return 5; } }; }\n\
               namespace legacy { namespace In { using namespace other; } }\n";
    let source = |ns: &str, import: &str| {
        format!(
            "#include \"dep.h\"\n\
             namespace {ns} {{ namespace In {{ struct Base {{ int m() {{ return 4; }} }}; }} }}\n\
             {import}struct D : {ns}::In::Base, other::Base {{}};\n\
             template <class T> int g(T x) {{ return x.legacy::In::Base::m(); }}\n\
             int main() {{ return g(D{{}}); }}\n"
        )
    };
    let import = "namespace legacy { namespace In { using ::acme::In::Base; } }\n";
    let created = "created legacy::In::<using ::acme::In::Base>\n\
                   created legacy::In::<shadow acme::In::Base>\n";
    for standard in ["c++20", "c++23"] {
        for (tag, import, created, value, want, kinds) in [
            ("kept", import, created, 4, ("not_verified", 2), &[][..]),
            ("deleted", "", "", 5, ("not_verified", 0), &["changed", "derived_changed"][..]),
        ] {
            let tag = format!("import-{tag}-{standard}");
            let f = Fixture::new(&format!("wp630-{tag}"));
            f.write("dep/dep.h", dep);
            let include = format!("-I{}", Fixture::text(&f.path("dep")));
            let (pre, post) = (source("legacy", ""), source("acme", import));
            let path = f.write("s/m.cpp", &pre);
            let image = f.write("post/m.cpp", &post);
            for (file, value) in [(&path, 4), (&image, value)] {
                let exe = f.path("program");
                let mut link = oracle::oracle().link();
                link.args([&format!("-std={standard}"), &include]).arg(file).arg("-o").arg(&exe);
                let built = run_bounded(link);
                assert_eq!(built.code(), Some(0), "{tag}: {built:?}");
                let ran = run_bounded(proc::built(&exe));
                assert_eq!(ran.code(), Some(value), "{tag}: {}", file.display());
            }
            f.db(&["m.cpp"]);
            let commands = std::fs::read_to_string(f.path("cdb.json")).unwrap();
            let flags = format!("-std={standard} {include}");
            f.write("cdb.json", &commands.replace("-std=c++17", &flags));
            let plan = f.parse();
            f.write("move.txt", &format!("relocate legacy => :: acme\n{created}"));
            let (verdict, stale) = both_forms(&f, &plan, &path, &pre, &post);
            assert_eq!((verdict.as_str(), stale), want, "{tag}");
            let report = json::parse(&std::fs::read(f.path("report.json")).unwrap()).unwrap();
            let groups = get(&report, "findings.groups").as_array().unwrap();
            let found: Vec<_> = groups.iter().map(|group| str_at(group, "kind")).collect();
            assert_eq!(found, kinds, "{tag}");
        }
    }
}
