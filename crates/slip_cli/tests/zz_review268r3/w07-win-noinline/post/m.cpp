namespace acme { __declspec(noinline) int a() { return 1; } }
int u() { return acme::a(); }
