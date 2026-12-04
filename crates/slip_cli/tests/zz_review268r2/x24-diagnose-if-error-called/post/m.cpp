namespace acme { int a() __attribute__((diagnose_if(true, "bad", "error"))); int a() { return 1; } }
int u() { return acme::a(); }
