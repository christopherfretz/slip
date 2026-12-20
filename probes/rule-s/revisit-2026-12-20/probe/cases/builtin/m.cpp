namespace lib { int foo(int,int);
template <class T, T... v> struct seq { };
template <class U> int uses_builtin(U u) { __make_integer_seq<seq, int, 3> s; (void)s; __type_pack_element<0, int, long> x = 0; return foo(1, 2) + x; }
template <class U> int clean(U u) { return foo(1, 2); }
}
int ua() { return lib::uses_builtin(1) + lib::clean(1); }
