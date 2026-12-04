namespace acme { __attribute__((foo_bar_baz)) int a() { return 1; } }
int u() { return acme::a(); }
