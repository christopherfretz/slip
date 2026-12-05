namespace legacy { struct X {  operator int() { return 1; } }; }
int u() { return legacy::X(); }
