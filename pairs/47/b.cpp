int g(int);
int f() { g(1); thread_local int s = 1; return s; }
