namespace n { struct A { }; int hit(A); }
template<class T> int f(T x) requires requires { hit(x); } { return 7; }
int a = f(n::A());
