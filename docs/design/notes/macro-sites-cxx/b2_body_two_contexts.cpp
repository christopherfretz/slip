// Shape B, a shared macro: one body token, expansions in two contexts.
// UNROOTED body edit `inner::g`: right in acme, wrong (or ill-formed) elsewhere.
// ROOTED body edit `::acme::inner::g`: one text, right in every context.
namespace acme { namespace inner { inline int g() { return 1; } } }
namespace other { namespace inner { inline int g() { return 2; } } }
#if defined(ROOTED)
#define CALL() ::acme::inner::g()
#else
#define CALL() inner::g()
#endif
namespace acme { int a() { return CALL(); } }
namespace other { int b() { return CALL(); } }
int main() { return acme::a() * 10 + other::b() == 11 ? 0 : 1; }
