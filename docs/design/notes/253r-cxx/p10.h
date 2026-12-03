namespace acme {
#ifdef USE_V2
inline namespace v2 { constexpr int f() { return 2; } }
#else
inline namespace v1 { constexpr int f() { return 1; } }
#endif
}
namespace legacy { constexpr int u() { return SPELL(); } }
