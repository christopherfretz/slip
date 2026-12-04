namespace acme { typedef int T __attribute__((carries_dependency)); int a() { T t = 1; return t; } }
int u() { return acme::a(); }
