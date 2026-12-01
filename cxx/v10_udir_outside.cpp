namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }
namespace legacy { constexpr int operator|(ext::E, ext::E) { return 0; } struct K { int v; }; }
using namespace legacy;
int main() { return (ext::ex | ext::ey) + K{}.v; }
