namespace acme { int a(int *p) __attribute__((nonnull(1))); int a(int *p) { return p ? 1 : 0; } }
int u() { return acme::a(nullptr); }
