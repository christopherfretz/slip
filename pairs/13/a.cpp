int g(int);
void f() { g(1); asm goto("jmp %l0" :::: A); A:; B:; }
