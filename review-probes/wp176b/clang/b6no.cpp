namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { enum E { e0 }; }; }
namespace base_ns { int g(outer_ns::Outer::E); }
int u = g(outer_ns::Outer::e0);
