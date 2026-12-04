namespace acme { int a(const char *f, ...) __attribute__((format(printf, 1, 2))); int a(const char *f, ...) { return 1; } }
int u() { return acme::a("%s", 1); }
