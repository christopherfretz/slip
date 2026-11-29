int g(int);
int f(int x, int y) { g(1); return [&v = y] { return v; }(); }
