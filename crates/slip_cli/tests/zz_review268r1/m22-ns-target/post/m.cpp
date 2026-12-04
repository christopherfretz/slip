namespace acme __attribute__((target("avx2"))) { int a() { return 1; } }
int u() { return acme::a(); }
