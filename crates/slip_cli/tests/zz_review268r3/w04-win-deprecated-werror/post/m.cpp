namespace acme { __declspec(deprecated) int a() { return 1; } }
int u() { return acme::a(); }
