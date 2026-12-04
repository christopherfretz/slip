namespace acme { inline namespace __attribute__((visibility("default"))) v1 { int f() { return 1; } } }
int u() { return acme::f(); }
