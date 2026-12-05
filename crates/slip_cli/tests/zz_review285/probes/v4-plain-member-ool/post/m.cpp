namespace acme { struct X { int a(); }; __attribute__((availability(android, unavailable))) int X::a() { return 1; } }
int u() { return acme::X().a(); }
