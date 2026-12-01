namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }
namespace acme { constexpr int operator|(ext::E, ext::E) { return 0; } struct K { int v; }; }
namespace legacy {} using namespace legacy;
int main() { return (ext::ex | ext::ey) + acme::K{}.v; }
