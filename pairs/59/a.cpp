int g(int);
int f(int x) { g(1); switch (x) { case 1 ... 3: return 1; } return 0; }
