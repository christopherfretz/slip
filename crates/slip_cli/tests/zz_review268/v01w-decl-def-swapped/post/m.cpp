namespace acme { int f(); }
namespace acme __attribute__((visibility("hidden"))) { int f() { return 1; } }
int u() { return acme::f(); }
