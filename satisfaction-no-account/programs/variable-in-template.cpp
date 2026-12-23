namespace n { struct A { }; int hit(A); }
template<class T> concept C = requires(T t) { hit(t); };
template<class T> int f(T t) { C auto x = t; return 7; }
int a = f(n::A());
