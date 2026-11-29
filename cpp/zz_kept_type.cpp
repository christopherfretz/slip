#include <stdio.h>
constexpr bool K = true;
int x5 = 5;
long long z_before() { long long r = K ? -1 : 1u; return r; }
long long z_after() { long long r = -1; return r; }
double d_before() { auto r = K ? 1 : 2.5; return r / 2; }
double d_after() { auto r = 1; return r / 2; }
int y_before() { int r = K && x5; return r; }
int y_after() { int r = x5; return r; }
unsigned long s_before() { return sizeof(K ? 'a' : 1); }
unsigned long s_after() { return sizeof('a'); }
int main() { printf("z %lld %lld | d %g %g | y %d %d | s %lu %lu\n", z_before(), z_after(), d_before(), d_after(), y_before(), y_after(), s_before(), s_after()); }
