namespace legacy::sys2 {
constexpr int mover0() { return 0; }
constexpr int mover1() { return 1; }
constexpr int mover2() { return 2; }
constexpr int mover3() { return 3; }
constexpr int mover4() { return 4; }
constexpr int mover5() { return 5; }
constexpr int mover6() { return 6; }
constexpr int mover7() { return 7; }
}
namespace legacy::sys { int stays(); }
using namespace legacy;
static_assert(sys2::mover7() == 7);
int main() { return sys2::mover7() == 7 ? 0 : 1; }
