namespace n { struct A { }; int hit(A); }
template<class T> concept C = requires(T t) { hit(t); };
template<class T> C auto f(T t) { return t; }
n::A a = f(n::A());
