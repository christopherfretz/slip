namespace legacy { struct X {  X() {} int a() { return 1; } }; }
int u() { return legacy::X().a(); }
