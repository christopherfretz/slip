namespace acme { struct X { [[clang::reinitializes]] int a() const { return 1; } }; }
int u() { return acme::X().a(); }
