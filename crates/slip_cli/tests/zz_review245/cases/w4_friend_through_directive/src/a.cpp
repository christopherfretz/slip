namespace legacy {
namespace impl { struct X { static constexpr int peek(auto t) { return requires { t.p; } ? 1 : 3; } }; }
using namespace impl;
struct C { friend class X; private: int p = 1; };
}
int main() { return legacy::impl::X::peek(legacy::C{}); }
