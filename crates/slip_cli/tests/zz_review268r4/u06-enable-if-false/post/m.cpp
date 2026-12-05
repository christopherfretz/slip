namespace acme { int a() __attribute__((enable_if(false, "no"))); int a() { return 1; } }
int u() { return acme::a(); }
