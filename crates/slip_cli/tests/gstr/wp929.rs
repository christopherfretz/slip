//! WP-929 (`spec/landed/verify/WP-929.md`): what verify says of a printed name whose white
//! space an edit moves, for edits that the requalifier does not write.
use super::*;

/// `printed` replaced by `image` in a source that prints it, directly and from a macro
/// body: verified if only the renamed name is another in the text, and otherwise refused.
#[test]
fn wp929_a_printed_name_is_accepted_only_with_its_white_space() {
    let one = "one()";
    let in_one = "in::one()";
    let cases = [
        (one, "legacy ::one", "acme ::one", true),
        (one, "legacy ::one", "acme\n::one", true),
        (one, "legacy ::one", "::acme ::one", true),
        (one, "legacy ::one", "acme:: one", false),
        (one, "legacy ::one", "acme::one", false),
        (one, "legacy ::one", "acme :: one", false),
        (one, "legacy\n::one", "acme::\none", false),
        (one, "legacy::one", "acme ::one", false),
        (one, "legacy::one", "acme:: one", false),
        (in_one, "legacy ::in::one", "acme ::in::one", true),
        (in_one, "legacy ::in::one", "acme::in:: one", false),
        (in_one, "legacy ::in::one", "acme:: in::one", false),
        (in_one, "legacy:: in ::one", "acme:: in ::one", true),
        (in_one, "legacy:: in ::one", "acme ::in:: one", false),
    ];
    for (nth, (entity, printed, image, accepted)) in cases.into_iter().enumerate() {
        for body in [false, true] {
            // No macro body goes over a line without a splice.
            if body && (printed.contains('\n') || image.contains('\n')) {
                continue;
            }
            let used = if body {
                format!("#define ONE {printed}()\nint use() {{ return PRINT(ONE); }}\n")
            } else {
                format!("int use() {{ return SAID({printed}()); }}\n")
            };
            let src = format!(
                "namespace legacy {{ int one(); namespace in {{ int one(); }} }}
int said(const char *, int);
#define SAID(x) said(#x, (x))
#define PRINT(x) SAID(x)
{used}"
            );
            let tag = format!("wp929-{nth}-{body}");
            let fx = Fx::new(&tag, &[("a.cpp", &src)]);
            let o = fx.observer("a.cpp", &[], 0);
            fx.map_and_publish(&o);
            let key = fx.pre_key(&o, &format!("legacy::{entity}"));
            let edits = vec![
                ("namespace legacy", 0, lit("namespace acme")),
                (printed, 0, spelled(0, image)),
            ];
            let (ov, ov_id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
            let declared = ns_declared("acme", "legacy", vec![]);
            let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, declared);
            let what = format!("{tag}: `{printed}` to `{image}`");
            if accepted {
                assert_verified_with_strings(&what, &shard);
            } else {
                assert_mismatch_changed(&what, &shard);
            }
        }
    }
}
