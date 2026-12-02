namespace acme { namespace inner { struct X { template <class T> static constexpr int peek(T t) { return requires { t.p; } ? 1 : 3; } }; } }
namespace legacy { struct X { template <class T> static constexpr int peek(T t) { return requires { t.p; } ? 1 : 3; } };
namespace inner { struct C { friend X; private: int p = 1; }; } }
int main() { return legacy::X::peek(legacy::inner::C{}); }
