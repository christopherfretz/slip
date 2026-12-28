//! Review probe: the iterator and its free `!=` move together into the
//! namespace of the template that iterates them.

use super::*;

#[test]
fn zz_range_for_over_a_moved_iterator_with_a_free_operator_is_released() {
    let text = Text {
        w: "",
        t: SUM.t,
        own: "struct It { const int *p; int operator*() const { return *p; } It &operator++() { ++p; return *this; } };
inline bool operator!=(It a, It b) { return a.p != b.p; }
struct R { int a[2] = {1, 2}; It begin() const { return {a}; } It end() const { return {a + 2}; } };",
        main: "int main() { return acme::sum(legacy::R()); }",
        policy: "",
    };
    let ran = text.run("zz-loop-moved-free", &clang(), "c++17", &[]);
    moved(&ran, &clang(), "c++17", [3, 3]);
}
