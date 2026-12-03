//! Review 241 probes (zz, not for merge): T5 counters around Kiln WP-4018.
use super::{counter, counters_of};

fn show(tag: &str, src: &str) -> Vec<(String, u64)> {
    let cs = counters_of(src);
    let mut v: Vec<_> =
        cs.iter().filter(|(n, _)| n.starts_with("digest.operands.names")).cloned().collect();
    v.sort();
    eprintln!("== {tag}: {v:?}");
    cs
}

const HEAD: &str = "struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; struct R : Base {}; }
template <class U> int fg(U *, char (*)[4]);
template <class U> int fh(void (*)(U *), char (*)[4]);
";

#[test]
fn zz_review_241_t5_counters() {
    // The pinned example.
    let base = show(
        "base",
        &format!(
            "{HEAD}template <class T> struct G {{ friend int fg<>(G *, char (*)[sizeof(typename T::X)]); }};
G<n::S> gs;
G<n::R> gr;
"
        ),
    );
    // Only the `G *` parameter (no T::X).
    let g_only = show(
        "g_only",
        &format!(
            "{HEAD}template <class T> struct G {{ friend int fg<>(G *, char (*)[4]); }};
G<n::S> gs;
G<n::R> gr;
"
        ),
    );
    // Only `typename T::X`.
    let x_only = show(
        "x_only",
        &format!(
            "{HEAD}template <class U> int fx(int *, char (*)[sizeof(U)]);
template <class T> struct G {{ friend int fx<>(int *, char (*)[sizeof(typename T::X)]); }};
G<n::S> gs;
G<n::R> gr;
"
        ),
    );
    // `G *` nested in a function-type parameter (unqualified: the class owns it).
    let nested = show(
        "nested",
        &format!(
            "{HEAD}template <class T> struct G {{ friend int fh<>(void (*)(G *), char (*)[4]); }};
G<n::S> gs;
G<n::R> gr;
"
        ),
    );
    // The same nested, qualified friend (Kiln adopts nested params onto the Friend).
    let nested_q = show(
        "nested_q",
        &format!(
            "{HEAD}namespace q {{ template <class T> struct G {{ friend int ::fh<>(void (*)(G *), char (*)[4]); }}; }}
q::G<n::S> gs;
q::G<n::R> gr;
"
        ),
    );
    let _ = (counter(&base, "x"), g_only, x_only, nested, nested_q);
}
