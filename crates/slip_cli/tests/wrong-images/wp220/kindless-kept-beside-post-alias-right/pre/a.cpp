namespace legacy { struct T { int v; }; inline int m() { return 1; } }
int u(legacy::T t) { return t.v + legacy::m(); }
