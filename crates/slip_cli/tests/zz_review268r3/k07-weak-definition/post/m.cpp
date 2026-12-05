namespace acme { int a() __attribute__((weak)); int a() { return 1; } }
int u() { return acme::a(); }
