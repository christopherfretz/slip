namespace acme __attribute__((visibility("hidden"))) { int f(); }
namespace acme { }
int acme::f() { return 1; }
