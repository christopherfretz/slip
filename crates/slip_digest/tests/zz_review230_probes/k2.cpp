namespace a { extern "C" { struct S { friend void cf(int); }; } }
namespace b { extern "C" void cf(int) {} }
