// control: through an alias outside the root. keep is right.
namespace x { inline int v = 1; }
namespace AL = ::x;
namespace legacy { using namespace AL; inline int g() { return v; } }
int main() { return legacy::g(); }
