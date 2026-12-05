namespace acme { template<class T> using A [[clang::availability(android, unavailable)]] = T; }
int u() { acme::A<int> t = 1; return t; }
