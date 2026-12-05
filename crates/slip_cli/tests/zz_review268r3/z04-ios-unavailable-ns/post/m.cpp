namespace acme __attribute__((availability(ios, unavailable))) { int a() { return 1; } }
int u() { return acme::a(); }
