namespace acme { template<class T> struct X; template<class T> struct X<T*> { int a(); }; template<class T> __attribute__((error("boom"))) int X<T*>::a() { return 1; } }
int u() { return acme::X<int*>().a(); }
