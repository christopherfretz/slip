namespace acme { struct __attribute__((reinitializes)) S { int x; }; }
int u() { acme::S s{1}; return s.x; }
