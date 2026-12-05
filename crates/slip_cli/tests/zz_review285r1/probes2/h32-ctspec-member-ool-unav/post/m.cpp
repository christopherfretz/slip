namespace acme { template<class T> struct X; template<> struct X<int> { int a(); }; __attribute__((availability(android, unavailable))) int X<int>::a() { return 1; } }
int u() { return acme::X<int>().a(); }
