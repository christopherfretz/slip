namespace other {
int u = 1;
}
namespace ns {
static void sf() {}
namespace {
int anon_x = 1;
void anon_f() {}
}
const int k = 42;
using other::u;
using namespace other;
static_assert(true);
}
