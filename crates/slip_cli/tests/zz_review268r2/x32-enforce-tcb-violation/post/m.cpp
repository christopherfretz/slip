namespace acme { int b(); int a() __attribute__((enforce_tcb("t"))); int a() { return b(); } int b() { return 1; } }
int u() { return acme::a(); }
