namespace acme { int g(int x) { return x; } int helper() { return 1; } }
int a = acme::g(1) + acme::helper();
