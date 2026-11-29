namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct Q { Q operator()(int) const { return *this; } bool operator==(const Q&) const { return true; } };
template <class T> bool ff(T t) { return t(1)(2) == t(3); }
bool f1 = ff(Q{});
template <class T> bool fe(T t) { return t()() == t(); }
struct Z { Z operator()() const { return *this; } bool operator==(const Z&) const { return true; } };
bool f2 = fe(Z{});
