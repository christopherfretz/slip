namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
namespace legacy {
namespace mid { using namespace ::hub; inline int m() { return 0; } }
namespace in {
using namespace ::legacy::mid;
inline int f() { return h(1); }
}
}
int main() { return legacy::in::f() * 10 + legacy::mid::m(); }
