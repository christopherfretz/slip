namespace acme { template<class T> __attribute__((error("boom"))) int a(); }
int u() { return acme::a<int>(); }
