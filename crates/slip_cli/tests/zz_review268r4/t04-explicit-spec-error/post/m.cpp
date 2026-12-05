namespace acme { template<class T> int a(); template<> __attribute__((error("boom"))) int a<int>(); }
int u() { return acme::a<int>(); }
