namespace N{struct S{enum class G{a,b};};} template<class T> int h(N::S::G e){ using enum N::S::G; return e==a; }
