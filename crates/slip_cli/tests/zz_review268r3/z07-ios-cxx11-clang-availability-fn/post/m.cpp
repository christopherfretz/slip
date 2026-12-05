namespace acme { [[clang::availability(ios, unavailable)]] int a(); int a() { return 1; } }
int u() { return acme::a(); }
