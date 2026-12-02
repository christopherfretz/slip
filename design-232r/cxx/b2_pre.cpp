namespace ext { constexpr int h(int) { return 1; } struct E { int e; }; }
constexpr int h(long) { return 2; }
namespace legacy { using namespace ::ext; struct S { int s; }; }
namespace legacy { using namespace ::ext; struct M { E y; }; }
namespace legacy { constexpr int k() { return h(1); } }
int main() { return legacy::k(); }
