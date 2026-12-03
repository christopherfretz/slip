// pre: namespace legacy { class K { public: int g(); }; inline int use(K &k) { return k.g(); } }   K stays (S2), use moves
// dep (read-only, another binary): int legacy::K::g() { return 7; }   and a use  legacy::K
#if defined(WHOLE)
namespace acme { class K { public: int g(); }; inline int use(K &k) { return k.g(); } }
#elif defined(WRAP)
namespace legacy { class K { public: int g(); }; } namespace acme { inline int use(legacy::K &k) { return k.g(); } }
#else
namespace legacy { class K { public: int g(); }; inline int use(K &k) { return k.g(); } }
#endif
int legacy::K::g() { return 7; }
int main() { legacy::K k; return k.g() == 7 ? 0 : 1; }
