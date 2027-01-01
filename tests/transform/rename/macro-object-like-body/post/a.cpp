namespace a {
int g(int x) { return x; }
#define NAME g
int u() { return NAME(1); }
}
