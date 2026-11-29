// clang ground truth for 12 checker_only samples (fold_differential, my zz_diff log)
#define CAST(w, v) ((_BitInt(w))(v))
struct X {}; int make(X); X x;
template <class T, class U> constexpr bool same = false; template <class T> constexpr bool same<T, T> = true;
// BitInt class
static_assert((int)CAST(sizeof(make(x)) * 8, 1) == 1);                           // 1 CStyleCast to int
static_assert(CAST(sizeof(make(x)) * 8, 1) == 1);                                // 2 ParenExpr _BitInt(32)
static_assert((unsigned _BitInt(200))1 == 1);                                    // 3 width 200 value 1
static_assert((_BitInt(8))0 == 0);                                               // 4 iife-bitint 0
static_assert(0x10000000000000000__uwb == (unsigned _BitInt(65))((unsigned __int128)1 << 64)); // 5
static_assert(same<decltype(0x10000000000000000__uwb), unsigned _BitInt(65)>);   // 5b width 65
static_assert(0x20000000000000000__uwb == (unsigned __int128)1 << 65);           // 6
static_assert(same<decltype(0x20000000000000000__uwb), unsigned _BitInt(66)>);   // 6b width 66
static_assert(0x1__uwb == 1 && same<decltype(0x1__uwb), unsigned _BitInt(1)>);   // 7 width 1
// reference-binding class (ExprWithCleanups / MaterializeTemporaryExpr)
constexpr int k = 2;
constexpr const int &r1 = 1;      static_assert(r1 == 1);  // 8
constexpr const int &r2 = 1 + 2;  static_assert(r2 == 3);  // 9
constexpr const int &r3 = k + 1;  static_assert(r3 == 3);  // 10
constexpr const int &r4 = 2;      static_assert(r4 == 2);  // 11
const int &r5 = 1; int n1() { return r5; }  // 12 non-constexpr reference binding, value 1 at run time
int main() { return n1() == 1 ? 0 : 1; }
