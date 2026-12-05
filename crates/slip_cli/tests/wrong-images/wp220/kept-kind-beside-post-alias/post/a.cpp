namespace acme { struct T { int v; }; inline int m() { return 1; } }
namespace legacy { using T = acme::T; }
int u(acme::T t) { return t.v + acme::m(); }
