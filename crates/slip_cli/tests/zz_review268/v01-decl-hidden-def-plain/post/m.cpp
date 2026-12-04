namespace acme __attribute__((visibility("hidden"))) { int f(); }
namespace acme { int f() { return 1; } }
int u() { return acme::f(); }
