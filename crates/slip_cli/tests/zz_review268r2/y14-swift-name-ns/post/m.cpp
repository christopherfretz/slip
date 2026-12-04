namespace acme __attribute__((swift_name("x"))) { int a() { return 1; } }
int u() { return acme::a(); }
