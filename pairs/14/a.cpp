int g(int);
int f(int x) { g(1); asm("" : "+r"(x)); return x; }
