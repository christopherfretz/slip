// §9.3: a block opened by an owned macro (BEGIN_NS) whose expansion holds a stayer is refused and
// "the blocks of that macro stay whole": one stayer anywhere pins every block the macro opens.
// But the agreed edit at the definition plus an ordinary tier-0 wrap in the expanding file is
// well-formed: the wrap's halves need only the chain the expansion opened.
namespace legacy { template <class T> struct Info { static constexpr int v = 0; }; }   // dependency
#ifdef POST
#define BEGIN_NS namespace acme {
#else
#define BEGIN_NS namespace legacy {
#endif
#define END_NS }
BEGIN_NS
struct Mine {};
#ifdef POST
} namespace legacy {                    // wrap, tier 0, in this file
template <> struct Info<acme::Mine> { static constexpr int v = 1; };
} namespace acme {
#else
template <> struct Info<Mine> { static constexpr int v = 1; };
#endif
constexpr int g() { return legacy::Info<Mine>::v; }
END_NS
#ifdef POST
static_assert(acme::g() == 1);
#else
static_assert(legacy::g() == 1);
#endif
int main() {}
