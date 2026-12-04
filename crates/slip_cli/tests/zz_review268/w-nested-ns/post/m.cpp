namespace acme { namespace inner { int f() { return 1; } } }
int u() { return acme::inner::f(); }
