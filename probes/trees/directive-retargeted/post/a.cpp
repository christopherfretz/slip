namespace acme {
constexpr int mine = 4;
}
using namespace acme;
constexpr int g() { return mine; }
static_assert(g() == 4);
