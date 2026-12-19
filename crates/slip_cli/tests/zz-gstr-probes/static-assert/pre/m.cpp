void use(int);
#define CHECK(e) do { static_assert((#e)[0] == 'f', "first char"); use(e); } while (0)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)); }
