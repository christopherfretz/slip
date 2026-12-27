enum class E{a,b}; using A=E; template<class T> int h(E e){ using enum A; return e==a; }
