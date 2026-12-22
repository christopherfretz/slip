struct S { int bits : 3; const int k; int& r; void m() const; static long s; struct { char in; }; };
enum E { e0 };
enum class F : short { f0 };
int i;
int& ri = i;
int&& rr = 1;
const volatile int cv = 1;
extern int ub[];
int ub[3];
extern int never[];
int after[2];
extern int after[];
auto a = 1L;
decltype(auto) da = (i);
template <class T> T vt = T();
int use = vt<int>;
void p(const int n, int arr[4], int fn(int), S* const s, const int& cr);
auto af() { return 1; }
struct C { operator int(); C& operator=(const C&) = default; };
