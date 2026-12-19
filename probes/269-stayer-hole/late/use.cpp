namespace legacy::sys2 { constexpr int mover() { return 7; } }
using namespace legacy;
namespace legacy::sys { int stays(); }
static_assert(sys2::mover() == 7);
int main() { return sys2::mover() == 7 ? 0 : 1; }
