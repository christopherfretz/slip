namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { enum E { e0 }; friend int hf(E) { return 0; } }; }
int u = hf(outer_ns::Outer::e0);
