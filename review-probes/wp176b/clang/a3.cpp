namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
using FP = void (*)(outer_ns::Outer::Inner, outer_ns::Outer);
namespace base_ns { int g(FP) { return 1; } }
FP fp;
int use_it() { return g(fp); }
