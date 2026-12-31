//! WP-903 (`docs/wp/WP-903.md`): a program that the front end refused before Kiln's
//! WP-6863. Reduced from real code.
use super::one_pass::by_digest;
use super::wp630_kiln_pin::ENGINE;
use super::wp630_known_base::{both_gcc, migrated_with};
use super::*;

/// `S s(m)` in a class template, where `m` is a member of a base that does not depend on
/// the template and another base does. The front end took the initializer for a copy and
/// said `no viable conversion from 'int' to 'S'`, because the constructor is `explicit`.
/// GCC and Clang accept the program. The same for the three other spellings of `m`.
///
/// The engine moves the whole program (`spec/verify.md` §8), and the image returns 7 as
/// before.
#[test]
fn wp903_a_direct_initialization_from_a_member_of_a_known_base_moves() {
    let _judge = by_digest();
    let gcc = both_gcc();
    let options = ENGINE;
    for (name, member) in
        [("plain", "m"), ("parentheses", "(m)"), ("this", "this->m"), ("qualified", "B::m")]
    {
        let source = format!(
            "namespace legacy {{\n\
             struct S {{ int n; explicit S(int v) : n(v) {{}} }};\n\
             template <class T> struct D {{}};\n\
             struct B {{ int m; }};\n\
             template <class T> struct X : B, D<T> {{\n\
             int f() {{ S s({member}); return s.n; }}\n\
             }};\n\
             }}\n\
             int main() {{ legacy::X<int> x; x.m = 7; return x.f(); }}\n"
        );
        for standard in ["c++17", "c++23"] {
            let tag = format!("explicit-from-base-{name}-{standard}");
            let (patch, report, summary, values) =
                migrated_with(&gcc, &tag, standard, options, &source, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            for line in ["+namespace acme {", "+int main() { acme::X<int> x;"] {
                assert!(patch.contains(line), "{tag}: `{line}`:\n{patch}");
            }
            assert_eq!(values, [vec![7; gcc.len() + 1], vec![7; gcc.len() + 1]], "{tag}");
        }
    }
}
