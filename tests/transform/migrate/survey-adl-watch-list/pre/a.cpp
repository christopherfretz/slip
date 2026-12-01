namespace legacy { struct S {}; int f(S) { return 1; } }
int g() { legacy::S s; return f(s); }
