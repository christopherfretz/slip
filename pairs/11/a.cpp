int g(int);
int f() { g(1); extern int q asm("lab1"); return q; }
