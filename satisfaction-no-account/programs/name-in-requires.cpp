namespace n { struct A { }; int hit(A); }
int f(auto x) requires requires { hit(x); } { return 7; }
int a = f(n::A());
