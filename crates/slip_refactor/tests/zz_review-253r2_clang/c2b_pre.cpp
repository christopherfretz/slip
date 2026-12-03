namespace x { inline int v = 2; }
namespace legacy { namespace m { } using namespace m; }
namespace legacy { namespace m { using namespace ::x; } inline int g() { return v; } }
int main() { return legacy::g(); }
