int g(int);
int f() try { g(1); return 1; } catch (int) { return 2; }
