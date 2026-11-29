int g(int);
int f(int x) { g(1); [[assume(x > 0)]]; return x; }
