namespace acme { using T __attribute__((availability(android, unavailable))) = int; }
int u() { acme::T t = 1; return t; }
