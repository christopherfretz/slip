int g(int);
int f() { g(1); return [v = 2] { return v; }(); }
