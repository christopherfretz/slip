namespace legacy { int a(const char *f, ...); int a(const char *f, ...) { return 1; } }
int u() { return legacy::a("%s", 1); }
