namespace acme { __attribute__((error("x"))) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
