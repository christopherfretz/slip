//! WP-652 (`docs/wp/WP-652.md`): `slip verify` compares a class that an elaborated type
//! specifier first declares, `struct E *p`, at the place where it is written.
use super::wp734_attribute_tag::verdict;
use super::*;

/// `before` against `after`: the verdict, and the kind and name of each group.
fn compared(
    tag: &str,
    standard: &str,
    before: &str,
    after: &str,
) -> (String, Vec<(String, String)>) {
    let f = Fixture::new(&format!("wp652-{tag}-{standard}"));
    let c = standard.starts_with("c++");
    let (driver, file) = if c { ("clang++", "m.cpp") } else { ("clang", "m.c") };
    f.write(&format!("s/{file}"), before);
    f.write(&format!("post/{file}"), after);
    verdict(&f, driver, standard, file)
}

/// Hand-made images in which the class is another one, or has another definition. Each is
/// `changed` on its function, and a comment is no change.
#[test]
fn wp652_an_image_with_another_class_of_a_block_is_changed() {
    let two = "int main() { { struct E *a = nullptr; } { struct E *b = nullptr; return !b; } }\n";
    let one = "int main() { struct E *p = nullptr; { struct E *q = nullptr; return p == q; } }\n";
    let defined = "int main() { struct E *p = nullptr; struct E { char c[5]; }; return p ? 0 : sizeof(*p); }\n";
    for (form, before, after) in [
        ("two-blocks", two.to_owned(), two.replacen("{ {", "{ struct E *z = nullptr; {", 1)),
        (
            "other-block",
            one.to_owned(),
            one.replacen(
                "struct E *p = nullptr; {",
                "{ struct E *p = nullptr; } struct E *p = nullptr; {",
                1,
            ),
        ),
        ("definition", defined.to_owned(), defined.replace("[5]", "[3]")),
        ("namespace", format!("{two}struct E;\n"), format!("struct E;\n{two}")),
    ] {
        for standard in ["c++17", "c++20", "c++23"] {
            let (verdict, groups) = compared(form, standard, &before, &after);
            assert_eq!(verdict, "not_verified", "{form} {standard}: {groups:?}");
            let main = ("changed".to_owned(), "main()".to_owned());
            assert!(groups.contains(&main), "{form} {standard}: {groups:?}");
            let comment = before.replacen("struct E", "struct /* E */ E", 1);
            let same = compared(&format!("{form}-comment"), standard, &before, &comment);
            assert_eq!(same, ("verified".to_owned(), vec![]), "{form} {standard}");
        }
    }
}

/// C lets such a place define the class, or an unnamed one. A changed member type and a changed
/// width of a bit-field are `changed main()`. `wp734_attribute_tag.rs` has the attribute after a
/// structure.
#[test]
fn wp652_a_class_that_c_defines_inside_a_statement_is_compared() {
    for (form, statement) in [
        ("sizeof", "return sizeof(struct { MEMBER; });"),
        ("cast", "return ((struct T { MEMBER; } *)0) == 0;"),
        ("nested", "return sizeof(struct { struct { MEMBER; } n; });"),
        ("condition", "if (sizeof(struct { MEMBER; })) return 1; return 0;"),
    ] {
        let source =
            |member| format!("int main(void) {{ {} }}\n", statement.replace("MEMBER", member));
        for (change, before, after) in
            [("type", "int k", "unsigned k"), ("width", "int k : 3", "int k : 5")]
        {
            for standard in ["c11", "c17", "c23"] {
                let tag = format!("c-{form}-{change}");
                let (verdict, groups) = compared(&tag, standard, &source(before), &source(after));
                assert_eq!(
                    groups,
                    [("changed".to_owned(), "main()".to_owned())],
                    "{tag} {standard}"
                );
                assert_eq!(verdict, "not_verified", "{tag} {standard}");
                let same =
                    compared(&format!("{tag}-same"), standard, &source(before), &source(before));
                assert_eq!(same.0, "verified", "{tag} {standard}: {same:?}");
            }
        }
    }
}
