namespace acme { inline int f(); }
namespace acme __attribute__((visibility("hidden"))) { inline int f() { return 1; } }
int (*p)() = &acme::f;
