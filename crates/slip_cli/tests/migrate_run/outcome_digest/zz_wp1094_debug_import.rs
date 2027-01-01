//! Review probe: with `-g`, a using-declaration takes a first-use number at the
//! end of its block. A declaration that stays splits the block.
use super::super::emitted_images::clang;
use super::super::equal_undecided::Case;

/// Clang at `-g` numbers `A` when it writes the import of `m::u`. In the source the
/// name of `t<B>` is taken first, so `one()` returns 1. In the image it returns 0.
/// Nothing may be published.
#[test]
fn zz_wp1094_a_number_that_a_debug_import_takes_is_refused() {
    for (tag, stays, policy) in [
        ("zz-wp1094-import-class", "class Sink;", "stay legacy::Sink\n"),
        ("zz-wp1094-import-alias", "using Kept = int;", "stay legacy::Kept\n"),
    ] {
        let main = format!(
            "#include <typeinfo>
static auto aa = [] {{ return 1; }};
static auto bb = [] {{ return 2; }};
using A = decltype(aa);
using B = decltype(bb);
template <class T> static constexpr int t() {{ return 1; }}
namespace m {{ int u(A); }}
namespace legacy {{
using m::u;
{stays}
enum Mode {{ M = t<B>() }};
int one() {{ return typeid(A).name()[3] - '0'; }}
}}
int main() {{ return legacy::one(); }}\n"
        );
        let case = Case::with_policy(tag, policy, &[("m.cpp", &main), ("dep/dep.h", "")]);
        let options = ["--judged-control", "--outcome-digest", "only"];
        let (code, out, ran) = case.run_beside(&clang(), "c++20", &options, "\"-g\",\"-c\"", &[]);
        assert_eq!((code, &*ran.patch), (1, ""), "{tag}: {out}");
    }
}
