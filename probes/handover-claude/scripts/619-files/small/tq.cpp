namespace N{enum class F{a,b};} template<class T> int h(N::F e){ using enum N::F; return e==a; }
