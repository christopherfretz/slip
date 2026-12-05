namespace acme { template<class T> struct X { [[clang::reinitializes]] static int a() { return 1; } }; }
int u() { return acme::X<int>::a(); }
