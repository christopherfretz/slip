namespace acme __attribute__((visibility("hidden"))) { inline int f() { return 1; } }
int u() { return acme::f(); }
int (*p)() = &acme::f;
