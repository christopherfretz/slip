static union { int acme; };
namespace legacy { constexpr int g() { return 2; } }
inline int v() { return acme; }
