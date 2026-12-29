//! Review probes for WP-970: each passes at the head and kills one surviving
//! change of `fresh_name.rs` or `linker_strings.rs`.

use super::of;

#[test]
fn zz_wp970_a_made_string_the_record_loses() {
    let mut t = String::new();
    for i in 0..600 {
        t += &format!("#define F{i}(x) F{}(x)\n", i + 1);
    }
    t += "#define F600(x) x\n#define K(a) F0(#a)\nint B$();\nconst char *s = K(A);\n";
    let f = of(&t);
    assert_eq!(
        f.records.why.as_str(),
        "the preprocessing record does not say what became of the name",
        "{f:#?}"
    );
}

#[test]
fn zz_wp970_labels_are_asked_for_a_paste_alone() {
    let f = of("#define R(n) int reg_##n = 0;\nint B$();\nR(A)\nint x() __asm__(\"A\");\n");
    assert_eq!(f.records.why.as_str(), "an asm label or the text of an asm names it", "{f:#?}");
}

#[test]
fn zz_wp970_labels_are_asked_of_a_string_operand() {
    let f = of(
        "#define S(x) #x\nint B$();\nconst char *s = S(A); void g() { __asm__(\"\" : : \"r\"(\"A\")); }\n",
    );
    assert_eq!(f.records.why.as_str(), "an asm label or the text of an asm names it", "{f:#?}");
}
