namespace acme { int a() __attribute__((weak_import)); }
int u() { return acme::a(); }
