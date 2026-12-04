namespace acme { int seed(); inline int iv = seed(); }
int u() { return acme::iv; }
