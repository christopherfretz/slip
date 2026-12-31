// Probe: a const local whose value is read from the text of a name.
// c++ -std=gnu++23 (Clang 19). The program returns 1.
// slip plan --db cdb.json --store store
// slip rename --plan <id> --from legacy::Widget --to Widget_legacy --kind class --free-in acme --owned . --store store --write
// Seen: state verified, tier strict, 2 places written; the image returns 0.
// Permanent test: a known_limit_ test beside the two of crates/slip_cli/tests/rename/wp1081.rs.
namespace acme {}
namespace legacy { class Widget {}; }
template<class T> constexpr unsigned long len() { const char* s = __PRETTY_FUNCTION__; unsigned long n = 0; while (s[n]) ++n; return n; }
int main() { const bool b = len<legacy::Widget>() < 44; return b; }
