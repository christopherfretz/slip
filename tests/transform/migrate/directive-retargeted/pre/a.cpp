namespace legacy {
constexpr int mine = 4;
}
using namespace legacy;
constexpr int g() { return mine; }
static_assert(g() == 4);
