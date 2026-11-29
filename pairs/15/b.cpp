int g(int);
int f(int x) { g(1); [[assume(x > 1)]]; return x; }
