namespace acme { namespace x { struct T { static constexpr int v = 1; }; } }
namespace legacy { namespace x { struct T2 { static constexpr int v = 7; }; } }
namespace L = ::acme::x;                                                           // alias row edited
static_assert(L::T::v == 1);                                                       // `Same` in this image
int main() {}
