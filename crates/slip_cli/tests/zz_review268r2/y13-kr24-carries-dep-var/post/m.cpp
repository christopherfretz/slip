namespace acme { __attribute__((carries_dependency)) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
