#define NS legacy::
namespace legacy {
constexpr int mine = 1;
}
constexpr int g() { return NS mine; }
static_assert(g() == 1);
