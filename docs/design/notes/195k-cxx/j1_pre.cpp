// The image that is judged must be the image that is emitted.
namespace legacy { namespace x { struct T { static constexpr int v = 1; }; } }    // M
namespace legacy { namespace x { struct T2 { static constexpr int v = 7; }; } }   // S
namespace L = legacy::x;                                                           // retarget: M
static_assert(L::T::v == 1);                                                       // kept through the alias
int main() {}
