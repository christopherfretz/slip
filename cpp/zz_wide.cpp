typedef unsigned _BitInt(200) U200;
typedef _BitInt(200) S200;
constexpr bool b1 = (((U200)1 << 140) == 0);                 // false
constexpr int n1 = (int)((((U200)1 << 150) >> 150));         // 1
constexpr int n2 = (int)(((U200)1 << 140) >> 130);           // 1024
constexpr bool b2 = ((U200)-1 > (U200)(unsigned __int128)-1); // true
template <U200 V> struct W { static constexpr bool z = (V == 0); static constexpr int hi = (int)(V >> 140); };
constexpr bool b3 = W<((U200)1 << 140)>::z;                  // false
constexpr int n3 = W<((U200)3 << 140)>::hi;                  // 3
#define WIDE ((U200)1 << 129)
constexpr bool b4 = (WIDE != 0);                              // true
enum EW { EA = (int)((U200)1 << 140 >> 140), EB = (int)(((U200)5 << 129) >> 129) }; // 1, 5
constexpr unsigned __int128 big = (unsigned __int128)1 << 127;
constexpr bool i1 = ((__int128)big < 0);                     // true
constexpr bool i2 = (((unsigned __int128)-1) == ~(unsigned __int128)0); // true
constexpr bool i3 = ((__int128)(((unsigned __int128)1 << 127) - 1) > 0); // true
constexpr bool i4 = ((((__int128)1 << 126) - 1 + ((__int128)1 << 126)) > 0); // true (2^127-1)
constexpr bool k1 = ((_BitInt(129))1 << 128) < 0; // true: 1<<128 in signed 129 sets sign bit
constexpr int s1 = (int)(((unsigned _BitInt(100))1 << 99) >> 99); // 1
static_assert(!b1 && n1 == 1 && n2 == 1024 && b2 && !b3 && n3 == 3 && b4 && EA == 1 && EB == 5 && i1 && i2 && i3 && i4 && k1 && s1 == 1);
#ifdef UB
constexpr bool u1 = ((unsigned __int128)1 << 128) == 0;
constexpr bool u2 = ((__int128)1 << 127) * 2 == 0;
constexpr bool u3 = ((unsigned _BitInt(100))1 << 100) == 0;
constexpr bool u4 = -(__int128)((unsigned __int128)1 << 127) < 0;
#endif
int main() {}
