namespace acme { struct X { __attribute__((error("boom"))) X() {} int a() { return 1; } }; }
int u() { return acme::X().a(); }
