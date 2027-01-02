//! WP-1151: constant objects that point at each other, and a value that is read through a
//! constant array of pointers (`spec/digest.md` §11, scheme 37). The front end reads each
//! initializer once, and a pointer of a constant array when it is loaded. WP-1153: an address
//! that an object holds directly is stored without a read of the other object (scheme 38).
use super::*;

/// [`without_a_compiler`], by the digest alone. A front end that does not come to an end of a
/// unit is killed after a minute, by the limit that the tool has for a unit.
fn ended_in_time(tag: &str, case: &Case) -> Ended {
    let limit = ["--observer-timeout", "60"];
    let ended = without_a_compiler(tag, case, &[&ONLY[..], &limit].concat());
    let killed = [&ended.out, &ended.ran.said].iter().any(|s| s.contains("exceeded the observer"));
    assert!(!killed, "{tag}: the front end did not come to an end: {}", ended.out);
    ended
}

/// The image is published by the digest alone, and the program prints `expected` from the
/// source and from the image.
fn published_and_prints(tag: &str, main: &str, expected: &str) {
    let case = program(tag, main);
    let ended = ended_in_time(tag, &case);
    ended.published();
    assert_eq!(ended.table("accepted", "equal"), 1, "{}", ended.out);
    assert_eq!(ended.image("m.cpp"), main.replace("legacy", "acme"));
    // `published` has built the program of each tree.
    for tree in ["src", "image"] {
        let out = proc::program(ended.ran.root.join(tree).join("prog")).output().unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{tag}: {tree}");
    }
}

/// Each of four objects has a list of the addresses of the three others, and a number that is
/// converted from a constant of a floating type, which the front end reads at the end of the
/// namespace. The front end of before WP-1151 did not come to an end of them. The second program
/// has the addresses in the objects and no number; that front end read it, too.
#[test]
fn wp1151_constants_that_point_at_each_other_are_read_and_published() {
    let main = "extern \"C\" int printf(const char *, ...);
namespace legacy {
const double d = 1;
struct N { const N *const *others; int v; };
extern const N n0;
extern const N n1;
extern const N n2;
extern const N n3;
static const N *const others0[] = {&n1, &n2, &n3};
static const N *const others1[] = {&n0, &n2, &n3};
static const N *const others2[] = {&n0, &n1, &n3};
static const N *const others3[] = {&n0, &n1, &n2};
const N n0 = {others0, int(d)};
const N n1 = {others1, int(d)};
const N n2 = {others2, int(d)};
const N n3 = {others3, int(d)};
inline int depth() { return n0.others[0]->others[1]->others[2] == &n3; }
}
int main() { printf(\"%d\\n\", legacy::depth()); }\n";
    published_and_prints("wp1151-lists", main, "1\n");
    let main = "extern \"C\" int printf(const char *, ...);
namespace legacy {
struct N { const N *a, *b, *c; };
extern const N n0;
extern const N n1;
extern const N n2;
extern const N n3;
const N n0 = {&n1, &n2, &n3};
const N n1 = {&n0, &n2, &n3};
const N n2 = {&n0, &n1, &n3};
const N n3 = {&n0, &n1, &n2};
inline int depth() { return n0.a->b->c == &n3; }
}
int main() { printf(\"%d\\n\", legacy::depth()); }\n";
    published_and_prints("wp1151-addresses", main, "1\n");
}

/// The array designates objects that are defined after it. The initializer of `b` reads `a`
/// through it, and compares its own address; `k` is read by a `constexpr` function.
#[test]
fn wp1151_a_value_read_through_a_constant_array_of_pointers_is_the_same_before_and_after() {
    let main = "extern \"C\" int printf(const char *, ...);
namespace legacy {
const double d = 1;
struct S { const S *const *tab; int v; };
inline extern const S a, b;
static constexpr const S *tab[] = {&a, &b};
inline const S a = {tab, int(d) + (tab[0] == &a) * 10 + (tab[1] == &b) * 100};
inline const S b = {tab, int(d) + (tab[1] == &b) * 10 + tab[0]->v * 1000};
struct T { const T *next; int v; };
extern const T x0, x1;
constexpr const T *list[] = {&x0, &x1};
constexpr int read(int i) { return list[i]->v; }
constexpr T x1 = {&x0, 2};
constexpr T x0 = {nullptr, list[1]->v + 5};
constexpr int k = read(0) * 10 + list[1]->next->v;
}
int main() { printf(\"%d %d %d\\n\", legacy::a.v, legacy::b.v, legacy::k); }\n";
    published_and_prints("wp1151-array", main, "111 111011 77\n");
}

/// `n` objects, each with the addresses of the others in it and a number that is converted
/// from a constant of a floating type; `sum` reads `read` through them. The addresses are
/// members of their own, or the elements of one array (`array`).
fn records_with_addresses(n: usize, array: bool, read: &str) -> String {
    let others = |i: usize| (0..n).filter(move |&other| other != i);
    let (members, [open, close]) = if array {
        (format!("const N *o[{}]; ", n - 1), ["{", "}"])
    } else {
        let members = ["a", "b", "c"][..n - 1].join("; const N *");
        (format!("const N *{members}; "), ["", ""])
    };
    let names: Vec<_> = (0..n).map(|i| format!("n{i}")).collect();
    let mut objects = String::new();
    for i in 0..n {
        let addresses: Vec<_> = others(i).map(|other| format!("&n{other}")).collect();
        let addresses = addresses.join(", ");
        writeln!(objects, "const N n{i} = {{{open}{addresses}{close}, int(d)}};").unwrap();
    }
    format!(
        "extern \"C\" int printf(const char *, ...);
namespace legacy {{
const double d = 1;
struct N {{ {members}int v; }};
extern const N {};
{objects}int sum() {{ return {read}; }}
}}
int main() {{ printf(\"%d\\n\", legacy::sum()); }}\n",
        names.join(", ")
    )
}

/// Three and four objects that hold each other's addresses directly. The front end of before
/// WP-1153 does not come to an end of them: it read the other object for its address, and each
/// such read threw away what was known of the ones before.
#[test]
fn wp1153_three_records_that_hold_each_others_addresses_are_read_and_published() {
    let main = records_with_addresses(3, false, "n0.a->v + n1.b->v + n2.a->b->v");
    assert!(main.contains("\nconst N n1 = {&n0, &n2, int(d)};\n"), "{main}");
    published_and_prints("wp1153-three", &main, "3\n");
}

/// The same with four objects.
#[test]
fn wp1153_four_records_that_hold_each_others_addresses_are_read_and_published() {
    let main = records_with_addresses(4, false, "n0.a->v + n1.b->v + n2.c->v + n3.a->b->c->v");
    published_and_prints("wp1153-four", &main, "4\n");
}

/// The same with the addresses in an array that is a member.
#[test]
fn wp1153_the_same_with_the_addresses_in_an_array_member() {
    let main = records_with_addresses(3, true, "n0.o[0]->v + n1.o[1]->v + n2.o[0]->o[1]->v");
    assert!(main.contains("\nconst N n1 = {{&n0, &n2}, int(d)};\n"), "{main}");
    published_and_prints("wp1153-array-member", &main, "3\n");
}
