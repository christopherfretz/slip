namespace acme { int a() { return 1; } }
namespace acme __attribute__((deprecated("old"))) { int b() { return 2; } }
int u() { return acme::b(); }
