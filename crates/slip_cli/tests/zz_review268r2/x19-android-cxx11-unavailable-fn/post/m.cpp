namespace acme { [[clang::availability(android, unavailable)]] int a(); int a() { return 1; } }
int u() { return acme::a(); }
