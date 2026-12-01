namespace a { extern "C" int p2_cv; }
namespace b { extern "C" int p2_cv; }
extern "C" int p2_cv = 7;
namespace a { extern "C" int p2_cf(int); }
namespace b { extern "C" int p2_cf(int) { return 1; } }
int p2_use() { return a::p2_cv + b::p2_cv + a::p2_cf(1); }
