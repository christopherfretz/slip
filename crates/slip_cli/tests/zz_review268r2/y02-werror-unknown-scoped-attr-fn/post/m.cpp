namespace acme { [[vendor::foo]] int a() { return 1; } }
int u() { return acme::a(); }
