namespace acme __attribute__((section(".s"))) { int a() { return 1; } }
int u() { return acme::a(); }
