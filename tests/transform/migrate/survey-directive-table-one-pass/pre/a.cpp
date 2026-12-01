namespace legacy {
namespace a { int x = 1; }
namespace b { int y = 2; }
namespace c { int z = 3; }
}
using namespace legacy::a;
using namespace legacy::b;
int f() {
    using namespace legacy::c;
    return x + y + z;
}
