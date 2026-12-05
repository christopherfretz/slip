namespace acme { typedef int T __attribute__((availability(android, unavailable))); }
int u() { acme::T t = 1; return t; }
