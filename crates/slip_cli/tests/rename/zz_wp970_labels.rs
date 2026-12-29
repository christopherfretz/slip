//! Review probes for WP-970: asm labels beside an operand of the name.

use super::Tree;
use super::wp957::{COMPARE, Run};

const HEAD: &str = "#define LABEL(n) __asm__(\"_Z1\" #n \"v\")\nint g() { return 3; }\n";

#[track_caller]
fn stays(name: &str, rest: &str) {
    let text = format!("{COMPARE}{HEAD}{rest}");
    let files = [("src/a.cpp", text.as_str())];
    let run = Run {
        name,
        std: "gnu++23",
        files: &files,
        rename: ("g", "g2"),
        closed: true,
        ..Run::default()
    };
    let before = Tree::new(&format!("zz-{name}-before"));
    before.write("src/a.cpp", &text);
    assert_eq!(run.links(&before).code(), Some(0), "{name}: the source builds");
    let end = run.end();
    let after = run.links(&end.t);
    assert_eq!(after.code(), Some(0), "{name}: the image no longer links: {after:?}");
    end.unreleased();
}

#[test]
fn zz_wp970_a_label_on_a_function_template_specialization() {
    stays(
        "spec",
        "template<class T> int h();\ntemplate<> int h<int>() LABEL(g);\n\
         int main() { return h<int>(); }\n",
    );
}

#[test]
fn zz_wp970_a_label_on_a_member_specialization() {
    stays(
        "member",
        "template<class T> struct A { static int m(); };\ntemplate<> int A<int>::m() LABEL(g);\n\
         int main() { return A<int>::m(); }\n",
    );
}

#[test]
fn zz_wp970_a_label_on_a_friend_declaration() {
    stays("friend", "struct A { friend int h(A) LABEL(g); };\nint main() { return h(A{}); }\n");
}

/// Passes at the head: kills the mutant that asks labels only for a stringized name.
#[test]
fn zz_wp970_a_pasted_name_alone_asks_the_labels() {
    let text = format!(
        "{COMPARE}int counter = 3;\n#define R(n) int reg_##n = 0;\nR(counter)\n\
         extern int other __asm__(\"counter\");\nint main() {{ return other; }}\n"
    );
    let files = [("src/a.cpp", text.as_str())];
    let rename = ("counter", "counter2");
    let end = Run {
        name: "zz-paste",
        std: "gnu++23",
        files: &files,
        rename,
        closed: true,
        ..Run::default()
    }
    .end();
    end.unreleased();
}
