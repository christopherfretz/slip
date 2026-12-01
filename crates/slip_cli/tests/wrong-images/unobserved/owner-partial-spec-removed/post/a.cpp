namespace legacy { template <class T> struct T1 { static const int v = 0; }; }
namespace acme { int m() { return 2; } }
int u() { return acme::m(); }
