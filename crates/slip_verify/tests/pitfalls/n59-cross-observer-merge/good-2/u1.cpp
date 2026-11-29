namespace acme { int g2(int x) { return x; } int helper() { return 1; } }
int a = acme::g2(1) + acme::helper();
