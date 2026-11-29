int g(int);
int f() { g(1); return []<class T>(T v) { return 0; }(1); }
