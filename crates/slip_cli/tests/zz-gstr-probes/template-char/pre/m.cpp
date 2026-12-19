template <char C> int tag() { return C; }
#define CHECK(e) (tag<(#e)[0]>() + (e))
const int k = 2;
int f(int x) { return x + 1; }
int t() { return CHECK(f(k)); }
