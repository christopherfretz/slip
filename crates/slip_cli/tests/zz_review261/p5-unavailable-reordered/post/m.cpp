namespace acme { int a() { return 1; } }
namespace acme __attribute__((unavailable("old"))) { int b() { return 2; } }
int u() { return acme::b(); }
