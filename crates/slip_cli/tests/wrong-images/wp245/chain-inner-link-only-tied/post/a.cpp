namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
namespace acme { struct M { int m; }; using namespace ::hub; }
namespace legacy { constexpr int s() { return h(1); } }
int use() { return acme::M{1}.m + legacy::s(); }
