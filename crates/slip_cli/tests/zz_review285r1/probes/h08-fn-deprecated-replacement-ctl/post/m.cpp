namespace acme { __attribute__((deprecated("old", "b"))) int a() { return 1; } }
int u() { return acme::a(); }
