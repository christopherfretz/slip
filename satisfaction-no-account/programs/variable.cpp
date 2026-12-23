namespace n { struct A { }; int hit(A); }
template<class T> concept C = requires(T t) { hit(t); };
int f() { C auto x = n::A(); return 7; }
