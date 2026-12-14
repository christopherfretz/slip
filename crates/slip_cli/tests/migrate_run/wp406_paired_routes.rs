//! WP-406 (`spec/landed/migrate/WP-406.md`), end to end: the run summary counts
//! the ordinary routes the paired-route rule judged alive (`paired_routes`, the
//! round-0 survey's `m4.survey.paired_routes`). A global template's definition
//! finds `legacy::operator==` through the file-scope directive: the route is
//! alive on both sides, the operator moves while `unrelated` stays, and the image
//! verifies.
use super::*;

#[test]
fn wp406_summary_counts_alive_paired_routes() {
    let pre = "\
namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
constexpr int unrelated() { return 42; }
}
using namespace legacy;
template <class T> static constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
static_assert(fits(3ul));
int main() { return fits(3ul) && unrelated() == 42 ? 0 : 1; }
";
    let r = wp390_line_neutral::run("wp406-paired-routes", pre, "stay legacy::unrelated()\n");
    assert_eq!(r.codes, (0, 0), "{}", r.post);
    assert!(r.post.contains("using namespace legacy; using namespace ::acme;"), "{}", r.post);
    assert_eq!(get_str(&r.report, "verdict"), Some("verified"), "{:?}\n{}", r.report, r.post);
    assert!(get_u64(&r.summary, "paired_routes").is_some_and(|n| n > 0), "{:?}", r.summary);
}
