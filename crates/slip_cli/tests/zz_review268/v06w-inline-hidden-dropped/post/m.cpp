namespace acme { inline int f() { return 1; } }
int (*p)() = &acme::f;
