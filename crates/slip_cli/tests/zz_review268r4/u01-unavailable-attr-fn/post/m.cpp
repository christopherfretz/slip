namespace acme { __attribute__((unavailable("gone"))) int a() { return 1; } }
int u() { return acme::a(); }
