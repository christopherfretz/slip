namespace legacy { struct X { int a(); };  int X::a() { return 1; } }
int u() { return legacy::X().a(); }
