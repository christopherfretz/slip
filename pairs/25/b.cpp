int g(int);
int f(int x) { g(1); return sizeof(decltype((x))); }
