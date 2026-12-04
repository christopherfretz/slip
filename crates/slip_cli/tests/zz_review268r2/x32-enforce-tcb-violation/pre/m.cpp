namespace legacy { int b(); int a(); int a() { return b(); } int b() { return 1; } }
int u() { return legacy::a(); }
