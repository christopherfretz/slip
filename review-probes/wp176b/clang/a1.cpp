namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
namespace base_ns { int operator+(outer_ns::Outer::Inner, outer_ns::Outer) { return 1; } }
outer_ns::Outer::Inner iv; outer_ns::Outer ov;
int use_it() { return iv + ov; }
