// static_asserts for e01-e06 layout values, x86_64-linux-gnu
struct S1a { int a; int b; };
const unsigned long n1 = sizeof(S1a);
static_assert(n1 == 8);
struct A7 { char c; alignas(16) int x; };
static_assert(sizeof(A7) == 32 && alignof(A7) == 16 && __builtin_offsetof(A7, x) == 16);
struct In { int a; char c; };
struct OS { char c; In arr[3]; In one; };
static_assert(__builtin_offsetof(OS, arr[2]) == 20 && __builtin_offsetof(OS, arr[1].c) == 16 && __builtin_offsetof(OS, one.c) == 32);
template <class T> struct TS { char c; T v; };
static_assert(__builtin_offsetof(TS<double>, v) == 8 && __builtin_offsetof(TS<In>, v) == 4);
typedef int I16a __attribute__((aligned(16)));
struct TA { char c; I16a x; };
static_assert(__builtin_offsetof(TA, x) == 16 && sizeof(TA) == 32);
template <class T> struct Id { using type = T; };
I16a i16v;
static_assert(alignof(Id<I16a>::type) == 4);
static_assert(alignof(decltype(i16v)) == 16);
struct alignas(32) AR { int a; };
static_assert(sizeof(AR) == 32 && alignof(AR) == 32);
#pragma pack(push, 1)
struct PK { char c; int x; };
#pragma pack(pop)
static_assert(sizeof(PK) == 5 && __builtin_offsetof(PK, x) == 1);
struct PM { char c; int x __attribute__((packed)); };
static_assert(sizeof(PM) == 5);
struct BI { char c; _BitInt(65) x; };
static_assert(sizeof(BI) == 24 && alignof(BI) == 8 && __builtin_offsetof(BI, x) == 8);
struct BI2 { char c; _BitInt(129) x; };
static_assert(sizeof(BI2) == 32 && __builtin_offsetof(BI2, x) == 8);
static_assert(alignof(decltype(A7::x)) == 4 && sizeof(A7[2]) == 64);
// traits
struct S9 { int a; int b; }; struct E9 {}; struct BF9 { unsigned a : 32; }; struct BF9b { unsigned a : 32; };
struct PD { char c; int x; }; struct V9 { virtual void f(); };
struct CM1 { int a; int b; }; struct CM2 { int a; int b; }; struct CMB { int x; }; struct CMD : CMB {};
static_assert(__is_trivially_copyable(S9) && __is_standard_layout(S9) && __is_empty(E9) && !__is_empty(S9));
static_assert(__has_unique_object_representations(BF9) && !__has_unique_object_representations(PD));
static_assert(__is_layout_compatible(BF9, BF9b) && __is_pod(S9) && __is_trivially_relocatable(S9));
static_assert(!__is_trivially_relocatable(V9));
// clang 19: __builtin_is_corresponding_member undeclared
// clang 19: __builtin_is_pointer_interconvertible_with_class undeclared
static_assert(__is_pointer_interconvertible_base_of(CMB, CMD) && __is_polymorphic(V9) && __is_aggregate(S9));
static_assert(__has_unique_object_representations(S9) && !__is_trivially_equality_comparable(S9)); // clang: false (no defaulted ==)
// clang 19: __builtin_is_implicit_lifetime not a type trait
// pointer arithmetic
struct S10 { int a; int b; }; S10 arr10[4]; constexpr S10* p10 = arr10;
static_assert(!(arr10 + 1 == arr10 + 0) && !(p10 + 1 == p10) && (p10 + 3) - p10 == 3 && !(&arr10[1] == &arr10[0]));
static_assert((arr10 + 3) - arr10 == 3 && arr10 + 2 > arr10 + 1);
struct S11 { int a; int b; }; S11 m11[2][3];
static_assert(!(m11[1] == m11[0])); // &m11[1][0] - &m11[0][0]: not a constant expression (different arrays)
struct S12 { int a; int b; }; extern S12 e12[4];
static_assert(!(e12 + 1 == e12));
// closures / bit_cast
auto l1 = [x = 1] { return x; }; auto l2 = [] {};
static_assert(sizeof(l1) == 4 && sizeof(l2) == 1);
int gx = 5;
void f3() { auto l3 = [gx = gx, y = 2.0] { return gx + y; }; static_assert(sizeof(l3) == 16); }
struct S13 { int a; int b; }; struct H { S13 s; }; constexpr H h13{{1, 2}};
static_assert(__builtin_bit_cast(unsigned long, h13) == 0x200000001ul);
struct S14 { int a; int b; }; constexpr S14 s14{1, 2};
static_assert(__builtin_bit_cast(unsigned long, s14) == 0x200000001ul && __builtin_bit_cast(S14, 0x200000001ul).b == 2);
// e02
template <unsigned long N> struct W { static constexpr unsigned long v = N; }; struct S6 { int a; int b; }; W<sizeof(S6)> g6();
static_assert(decltype(g6())::v == 8);
template <class... T> constexpr unsigned long np = sizeof...(T); static_assert(np<int, long> == 2);
