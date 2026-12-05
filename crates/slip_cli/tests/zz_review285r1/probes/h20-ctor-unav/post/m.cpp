namespace acme { struct X { __attribute__((availability(android, unavailable))) X() {} int a() { return 1; } }; }
int u() { return acme::X().a(); }
