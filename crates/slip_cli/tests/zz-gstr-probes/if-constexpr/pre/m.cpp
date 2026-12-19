void ok();
void bad();
void use(int);
#define CHECK(e) do { if constexpr ((#e)[0] == 'f') ok(); else bad(); use(e); } while (0)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)); }
