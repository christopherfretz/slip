namespace n { struct A { }; int hit(A); }
template<class T> concept C = requires(T t) { hit(t); };
int f() { auto x = n::A(); static_assert(C<decltype(x)>); return 7; }
