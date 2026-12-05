namespace acme { template<class T> struct X { __attribute__((error("boom"))) int a(); }; }
int u() { return acme::X<int>().a(); }
