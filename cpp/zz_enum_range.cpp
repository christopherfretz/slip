// Each CHK(E, v) must be a constant expression iff v is in E's value range.
enum E1 { A1 };                 // [0,1]
enum E3 { A3, B3, C3 };         // [0,3]
enum E5 { A5 = 5 };             // [0,7]
enum N1 { X1 = -1 };            // [-1,0]
enum N2 { X2 = -3, Y2 = 2 };    // [-4,3]
enum N3 { X3 = -4 };            // [-4,3]
enum N4 { X4 = -5 };            // [-8,7]
enum Big { BA = 0x80000000u };  // [0, 2^32-1]
enum BigN { BN = -1, BP = 0x7fffffff }; // int [-2^31, 2^31-1]
enum L { LA = 1ull << 63 };     // [0, 2^64-1]
enum class S { a, b };          // int
typedef enum { TP, TQ } TE;     // [0,1]
using UE = E3;
template <int N> struct H { enum E { A = N }; };
enum Empty {};                  // [0,1]
template <class E, long long v> constexpr bool ok = (static_cast<E>(v), true);
#define IN(E, v) static_assert(ok<E, v>);
IN(E1, 0) IN(E1, 1) IN(E3, 3) IN(E5, 7) IN(N1, -1) IN(N1, 0) IN(N2, -4) IN(N2, 3) IN(N3, 3) IN(N3, -4)
IN(N4, -8) IN(N4, 7) IN(S, 12345) IN(TE, 1) IN(UE, 3) IN(H<5>::E, 7) IN(Empty, 1) IN(Big, 0xffffffffll) IN(BigN, -2147483648ll)
#ifdef OUT
constexpr auto o1 = static_cast<E1>(2);
constexpr auto o2 = static_cast<E3>(4);
constexpr auto o3 = static_cast<E5>(8);
constexpr auto o4 = static_cast<N1>(1);
constexpr auto o5 = static_cast<N1>(-2);
constexpr auto o6 = static_cast<N2>(4);
constexpr auto o7 = static_cast<N2>(-5);
constexpr auto o8 = static_cast<N4>(8);
constexpr auto o9 = static_cast<TE>(2);
constexpr auto o10 = static_cast<UE>(4);
constexpr auto o11 = static_cast<H<5>::E>(8);
constexpr auto o12 = static_cast<Empty>(2);
constexpr auto o13 = static_cast<E3>(4.0);
constexpr auto o14 = static_cast<E1>(static_cast<E3>(2));
constexpr auto o15 = static_cast<N3>(4);
#endif
int main() {}
