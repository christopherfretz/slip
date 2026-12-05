namespace legacy { struct S { static int f(); }; }
int u() { return legacy::S::f(); }
