namespace b0 { struct B0 {}; } namespace b1 { struct B1 {}; } namespace b2 { struct B2 {}; }
namespace n0 { struct O : b0::B0 { struct M : b1::B1 { struct I : b2::B2 {}; }; }; }
namespace b2 { int f(n0::O::M::I); }
int u = f(n0::O::M::I{});
