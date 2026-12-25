#define TWICE(x) x + x
#define SWAPPED(a, b) b - a
int f(int a) { return TWICE(a * 2) + SWAPPED(a, 3); }
