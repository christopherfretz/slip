namespace acme { __attribute__((diagnose_if(1, "boom", "error"))) int a() { return 1; } }
int u() { return acme::a(); }
