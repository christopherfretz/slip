int g(int);
int f() { g(1); extern int q asm("lab2"); return q; }
