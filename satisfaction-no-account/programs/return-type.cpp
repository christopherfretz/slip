namespace n { struct A { }; int hit(A); }
template<class T> concept C = requires(T t) { hit(t); };
C auto f() { return n::A(); }
