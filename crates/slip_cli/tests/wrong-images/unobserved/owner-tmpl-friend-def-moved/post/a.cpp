namespace legacy { template <class T> struct TM { friend int tf(TM &); }; struct Holder { TM<int> t; }; }
namespace acme { int tf(legacy::TM<int> &) { return 1; } int m() { return 2; } }
int u() { legacy::Holder h; return tf(h.t) + acme::m(); }
