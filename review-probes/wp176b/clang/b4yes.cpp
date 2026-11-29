namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
using P1 = void (*)(outer_ns::Outer::Inner);
namespace base_ns { int g(void (*)(P1, outer_ns::Outer)); }
void (*pp)(P1, outer_ns::Outer);
int u = g(pp);
