namespace acme { template<class T> struct O { template<class U> struct I { [[gnu::error("boom")]] int a() { return 1; } }; }; }
int u() { return acme::O<int>::I<int>().a(); }
