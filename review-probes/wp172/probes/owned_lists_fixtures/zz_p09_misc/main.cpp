struct P { int a; int b; };
namespace ns {
typedef struct { int z; } TS;
enum E { e1, e2 };
enum class F { f1 };
auto lam = [] { return 1; };
auto [p, q] = P{1, 2};
inline int iv = 3;
constexpr int cx = 4;
extern const int ec;
const int ec = 5;
inline namespace {
int ian = 6;
}
}
