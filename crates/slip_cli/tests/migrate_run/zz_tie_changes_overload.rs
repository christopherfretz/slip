//! A tie holds a using-directive in a linkage block, which no cut can split, so the
//! overload beside the directive stays in the old namespace. Its parameter type and
//! the template that calls it move. The instantiation then no longer finds the
//! overload by argument-dependent lookup and calls the generic one: the published
//! image links and returns another value. Without the tie rule the run stopped with
//! `content_key_split` and published nothing.
use super::*;

/// `run` compares what the program returns before and after.
fn case(tag: &str, beside: &str, files: &[(&str, &str)]) {
    let a = format!(
        "namespace legacy {{ int f() {{ return 0; }} {beside} }}\nint g();\n\
         int main() {{ return g(); }}\n"
    );
    let mut all = vec![("a.cpp", a.as_str())];
    all.extend(files);
    for mode in [&[][..], LADDERS] {
        run(tag, mode, &all, STAY_F);
    }
}

const TYPES: &str = "namespace legacy { struct T { int q; }; \
    template <class X> int operator+(X, long) { return 1; } \
    template <class X> int add(X x) { return x + 0; } }\n// apart\n// apart\n";
const OVERLOAD: &str = "inline int operator+(T, int) { return 4; }";

fn block(unit: &str) -> String {
    format!("namespace legacy {{\nextern \"C++\" {{\n{unit}\n{OVERLOAD}\n}}\n}}\n")
}

#[test]
fn zz_a_tie_must_not_change_which_overload_an_instantiation_calls() {
    let b = format!(
        "{TYPES}{}int g() {{ return legacy::add(legacy::T{{0}}); }}\n",
        block("using namespace detail;")
    );
    case("zz-overload", "using namespace detail;", &[("b.cpp", &b)]);
}

/// The same with the types, the template and the linkage block in an owned header.
#[test]
fn zz_a_tie_in_a_header_must_not_change_the_called_overload() {
    let h = format!("#pragma once\n{TYPES}{}", block("using namespace detail;"));
    let b = "#include \"h.h\"\nint g() { return legacy::add(legacy::T{0}); }\n";
    case("zz-overload-header", "using namespace detail;", &[("b.cpp", b), ("h.h", &h)]);
}

/// Control: the same program without a directive in the block. The block moves whole.
#[test]
fn zz_without_the_directive_the_overload_moves() {
    let b = format!("{TYPES}{}int g() {{ return legacy::add(legacy::T{{0}}); }}\n", block(""));
    case("zz-overload-control", "using namespace detail;", &[("b.cpp", &b)]);
}
