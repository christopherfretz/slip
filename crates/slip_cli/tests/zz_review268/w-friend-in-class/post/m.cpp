namespace acme { struct S { friend int ff(S) { return 1; } }; }
int u() { return ff(acme::S()); }
