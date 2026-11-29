int g(int);
int f() { g(1); return []<typename T, class U = int>(T v) { return 0; }(1); }
