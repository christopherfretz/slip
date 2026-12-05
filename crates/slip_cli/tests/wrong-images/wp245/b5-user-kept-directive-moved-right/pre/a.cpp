namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy { struct M { int m; }; using namespace ::ext; constexpr int s() { return h(1); } }
int use() { return legacy::M{1}.m + legacy::s(); }
