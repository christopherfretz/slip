void f(int a, int b) { asm("" : "=r"(a) : "r"(b)); (a); }
