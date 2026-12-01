static union { int acme; };
namespace acme { constexpr int g() { return 2; } }
inline int v() { return acme; }
