int g(int);
int f() { g(1); return []<int N = 1>() { return N; }(); }
