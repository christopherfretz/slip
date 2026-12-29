namespace llvm { struct B {}; void f(B); }
namespace llvm { void f(int); void g(){ f(0); } }
namespace llvm { struct A { B b; }; A h(A& a){ return a; } }
