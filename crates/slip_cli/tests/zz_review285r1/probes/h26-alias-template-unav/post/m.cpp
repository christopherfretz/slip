namespace acme { template<class T> using A __attribute__((availability(android, unavailable))) = T; }
int u() { acme::A<int> t = 1; return t; }
