namespace acme __attribute__((visibility("hidden"))) { inline namespace v1 { int f() { return 1; } } }
int u() { return acme::f(); }
