namespace [[deprecated("a")]] n { int a(); }
namespace n { int b(); }
int u1() { return n::b(); }
namespace k { int a(); }
namespace [[deprecated("k")]] k { int b(); }
int u2() { return k::a(); }
