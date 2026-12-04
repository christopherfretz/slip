namespace legacy { int a(int *p); int a(int *p) { return p ? 1 : 0; } }
int u() { return legacy::a(nullptr); }
