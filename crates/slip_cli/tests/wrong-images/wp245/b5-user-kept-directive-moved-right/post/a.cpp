namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace acme { struct M { int m; }; using namespace ::ext; }
namespace legacy { constexpr int s() { return ::ext::h(1); } }
int use() { return acme::M{1}.m + legacy::s(); }
