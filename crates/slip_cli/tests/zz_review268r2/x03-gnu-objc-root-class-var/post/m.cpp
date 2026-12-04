namespace acme { __attribute__((objc_root_class)) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
