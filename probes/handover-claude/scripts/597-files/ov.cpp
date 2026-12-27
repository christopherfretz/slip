struct A { virtual void f(); virtual ~A(); virtual A* c(); void h(); virtual void o(int); virtual void o(long); };
struct B : A { void f() override; B* c() override; void h(); void o(int) override; };
struct C : B { void f() final; };
struct L : virtual A { void f(); }; struct R : virtual A { void f(); };
struct DD : L, R { void f(); };
struct I1 { virtual void z(); }; struct I2 { virtual void z(); };
struct J : I1, I2 { void z(); };
void B::f() {}
template<class T> struct TB { virtual void t(T); }; 
struct TI : TB<int> { void t(int); };
template<class T> struct TD : TB<T> { void t(T); };
template<class T> struct TE : A { void f(); };
template struct TD<int>; template struct TE<int>;
