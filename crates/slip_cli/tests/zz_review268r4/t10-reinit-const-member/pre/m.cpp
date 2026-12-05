namespace legacy { struct X { int a() const { return 1; } }; }
int u() { return legacy::X().a(); }
