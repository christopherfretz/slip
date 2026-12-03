// image of: dep/d.h (read-only)  namespace legacy { struct D {}; }
//           own.h  (owned, moves) namespace legacy { inline int g() { return 1; } }
//           s.h    (owned, shared) inline int use() { D_SPELL d; (void)d; return G_SPELL(); }
#ifdef DEP_FIRST
namespace legacy { struct D {}; }
namespace acme { inline int g() { return 1; } }
#else
namespace acme { inline int g() { return 1; } }
namespace legacy { struct D {}; }
#endif
inline int use() { D_SPELL d; (void)d; return G_SPELL(); }
int main() { return use() == 1 ? 0 : 1; }
