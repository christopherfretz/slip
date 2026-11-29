// Q3: samples of checker_only values (x86_64-linux-gnu, as Kiln's snippet target).
extern "C" int printf(const char*, ...);
// --- reference bindings (class A)
constexpr int k1 = 1;
constexpr const int &r1 = k1 + 1;          // resolved-value-temporary A: 2
constexpr int k2 = 2;
constexpr const int &r2 = k2 + 1;          // resolved-value-temporary B: 3
constexpr const int &r3 = 1 + 2;           // temporary-with-value: 3
static_assert(r1 == 2 && r2 == 3 && r3 == 3);
const int &le1 = 2;                        // LetData/extending A: 2
thread_local const int &th = 1;            // StorageDuration/Thread A: 1
struct Agg { const int &r = 1; };          // default_arg_rewritten: 1
Agg av{};
// --- _BitInt (class B)
unsigned _BitInt(80) bw = 0x10000000000000000__uwb;   // a-wide A: 2^64 (literal width 65)
unsigned _BitInt(80) bw2 = 0x20000000000000000__uwb;  // a-wide B: 2^65 (literal width 66)
static_assert(sizeof(0x10000000000000000__uwb) && __builtin_popcountg(0x10000000000000000__uwb) == 1);
static_assert(0x10000000000000000__uwb == (unsigned _BitInt(65))1 << 64);
static_assert(0x20000000000000000__uwb == (unsigned _BitInt(66))1 << 65);
static_assert((unsigned _BitInt(80))0x1__uwb == 1);    // bits-wide B: width-1 literal 1
namespace lib { struct X {}; int make(X); }
template <class T> int make(T);
lib::X x;
#define CAST(w, v) ((_BitInt(w))(v))
static_assert((int)CAST(sizeof(make(x)) * 8, 1) == 1);  // c37: 1
static_assert(sizeof(_BitInt(sizeof(make(x)) * 8)) == 4);
_BitInt([] { return 8; }()) bl = 0;                       // iife-bitint: 0, width 8
static_assert(sizeof(bl) == 1);
struct X2 { int b; };
_BitInt(sizeof(X2) * 8) bi = 0, bj = 0;                   // unread-group: width 32
static_assert(sizeof(bi) == 4);
// --- enum conversions (class C)
template <auto V> struct A {};
enum En1 { a1 };
static_assert((int)En1(0) == 0);                          // value-enum-type: 0
namespace acme { enum E { A, B }; }
template <auto N> struct V { static constexpr auto n = N; };
static_assert(V<acme::A>::n == 0 && V<acme::B>::n == 1);   // relocated-enumerator: 0, 1
int main() {
  volatile int one = 1; (void)one;
  printf("r1=%d r2=%d r3=%d le1=%d th=%d bw=%d bw2=%d bl=%d use=%d\n", r1, r2, r3, le1, th,
              (int)(bw >> 64), (int)(bw2 >> 65), (int)bl, (int)V<acme::A>::n + 10 * (int)V<acme::B>::n);
}
