namespace acme { struct X { int a(); }; __attribute__((error("boom"))) int X::a() { return 1; } }
int u() { return acme::X().a(); }
