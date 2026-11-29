int g(int);
int f(int x) { g(1); asm("" : "+m"(x)); return x; }
