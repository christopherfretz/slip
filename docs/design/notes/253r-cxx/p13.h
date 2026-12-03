// post-image: v1's opening is owned and moved; v2's is a dependency's and stays
#ifdef USE_V2
namespace legacy { inline namespace v2 { constexpr int f() { return 2; } } }
#else
namespace acme { inline namespace v1 { constexpr int f() { return 1; } } }
#endif
namespace legacy { }
namespace acme { }
constexpr int u() { return SPELL(); }   // shared header site, written legacy::f() before
