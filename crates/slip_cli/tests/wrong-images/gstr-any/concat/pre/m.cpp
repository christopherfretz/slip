void check(bool, const char *);
#define CAT(p, e) check((e), p #e)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CAT("x: ", f(k)==3); }
