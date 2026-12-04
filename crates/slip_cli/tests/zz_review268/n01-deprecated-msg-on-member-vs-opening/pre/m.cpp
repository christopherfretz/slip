namespace legacy { [[deprecated("m")]] int a() { return 1; } int b() { return 2; } }
int u() { return legacy::b(); }
