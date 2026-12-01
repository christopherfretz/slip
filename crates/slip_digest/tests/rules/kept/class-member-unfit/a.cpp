namespace legacy { struct S { int m() { return 1; } }; }
int u() { return legacy::S{}.m(); }
