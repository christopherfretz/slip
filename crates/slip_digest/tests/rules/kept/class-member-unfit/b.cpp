namespace acme { struct S { int m() { return 1; } }; }
int u() { return acme::S{}.m(); }
