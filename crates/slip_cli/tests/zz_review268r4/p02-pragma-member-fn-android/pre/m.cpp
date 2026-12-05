namespace legacy { struct S { static int a() { return 1; } }; }
int u() { return legacy::S::a(); }
