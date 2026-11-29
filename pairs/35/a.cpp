int g(int);
int f() { g(1); using T = int; return sizeof(T); }
