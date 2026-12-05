namespace legacy { struct X { static int a() { return 1; } }; }
int u() { return legacy::X::a(); }
