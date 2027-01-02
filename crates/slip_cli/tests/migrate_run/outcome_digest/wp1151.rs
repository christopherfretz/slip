//! WP-1151: constant objects that point at each other, and a value that is read through a
//! constant array of pointers (`spec/digest.md` §11, scheme 37). The front end reads each
//! initializer once, and a pointer of a constant array when it is loaded.
use super::*;

/// The image is published by the digest alone, and the program prints `expected` from the
/// source and from the image.
fn published_and_prints(tag: &str, main: &str, expected: &str) {
    let case = program(tag, main);
    let ended = without_a_compiler(tag, &case, &ONLY);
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
