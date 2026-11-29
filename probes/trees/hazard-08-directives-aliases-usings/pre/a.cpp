namespace legacy {
namespace a {
constexpr int x = 1;
}
namespace b {
constexpr int y = 2;
}
namespace c {
constexpr int z = 3;
}
}
using namespace legacy::a;
namespace B = legacy::b;
using legacy::c::z;
static_assert(x + B::y + z == 6);
