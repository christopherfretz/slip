"""the same unread, differing specification where main already compares: a class at namespace scope, and a constructor (WP-475)"""
from x616c import *
P={}
Zc='template<class T> struct Zc { Zc() noexcept(sizeof(f(T{}, 0)) == 1) { } };\n'
for n,u in {'ns_dtor':Z+'struct L { Z<E> m; ~L() = default; };\nint g() { L* p = nullptr; (void)p; return 7; }\n',
 'ns_dtor_plain_member':MM+'struct L { M7 m; ~L() = default; };\nint g() { L* p = nullptr; (void)p; return 7; }\n',
 'local_ctor':Zc+'int g() { struct L { Zc<E> m; L() = default; }; L* p = nullptr; (void)p; return 7; }\n',
 'local_ctor_plain_member':MM.replace('~M7','M7')+'int g() { struct L { M7 m; L() = default; }; L* p = nullptr; (void)p; return 7; }\n'}.items(): P[n]=(R,{'a.cpp':H+u+MAIN})
