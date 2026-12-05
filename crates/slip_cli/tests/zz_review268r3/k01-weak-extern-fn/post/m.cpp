namespace acme { int a() __attribute__((weak)); }
int u() { return acme::a(); }
