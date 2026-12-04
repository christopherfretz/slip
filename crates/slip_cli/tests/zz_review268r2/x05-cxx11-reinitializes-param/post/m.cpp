namespace acme { int a([[clang::reinitializes]] int x) { return x; } }
int u() { return acme::a(1); }
