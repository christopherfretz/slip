int g(int);
int f() { g(1); return []<int N = 2>() { return N; }(); }
