int f(int a, int b);
int g(int x) { return ::f(x + 1, (x)); }
