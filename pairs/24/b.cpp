int g(int);
int f(int x) { g(1); decltype(auto) y = (x); return y; }
