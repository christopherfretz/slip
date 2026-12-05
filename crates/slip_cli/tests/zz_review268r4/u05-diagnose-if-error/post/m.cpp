namespace acme { int a() __attribute__((diagnose_if(true, "no", "error"))); int a() { return 1; } }
int u() { return acme::a(); }
