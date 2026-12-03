// control: directive target names an outside namespace directly. keep is right.
namespace x { inline int v = 1; }
namespace legacy { using namespace x; inline int g() { return v; } }
int main() { return legacy::g(); }
