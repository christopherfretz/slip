namespace acme { __attribute__((try_acquire_capability(true))) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
