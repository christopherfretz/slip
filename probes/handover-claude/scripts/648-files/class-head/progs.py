SHOW=['nested_dir_stay','nested_dir_plain']
S='namespace legacy { inline int stays() { return 0; } }\n#include "dep/lookup.h"\n'
D={'dep/lookup.h':'#pragma once\nnamespace legacy { int only(); }\nusing namespace legacy;\n'}
P={
 'nested_dir_stay':{**D,'m.cpp':S+'namespace legacy { struct X { struct Inner; }; }\nstruct X::Inner { int value = 7; };\nint main() { return X::Inner{}.value; }\n'},
 'nested_dir_plain':{**D,'m.cpp':'#include "dep/lookup.h"\nnamespace legacy { struct X { struct Inner; }; }\nstruct X::Inner { int value = 7; };\nint main() { return X::Inner{}.value; }\n'},
 'nested_own_dir':{'m.cpp':'namespace legacy { struct X { struct Inner; }; }\nusing namespace legacy;\nstruct X::Inner { int value = 7; };\nint main() { return X::Inner{}.value; }\n'},
 'nested_qualified':{'m.cpp':'namespace legacy { struct X { struct Inner; }; }\nstruct legacy::X::Inner { int value = 7; };\nint main() { return legacy::X::Inner{}.value; }\n'},
 'nested_union_class':{**D,'m.cpp':'#include "dep/lookup.h"\nnamespace legacy { struct X { union U; class C; enum class E : int; }; }\nunion X::U { int v; };\nclass X::C { public: int v = 7; };\nenum class X::E : int { a = 7 };\nint main() { return X::C{}.v; }\n'},
 'ns_class':{**D,'m.cpp':'#include "dep/lookup.h"\nnamespace legacy { namespace d { struct Inner; } }\nstruct d::Inner { int value = 7; };\nint main() { return d::Inner{}.value; }\n'},
 'tmpl_nested':{**D,'m.cpp':'#include "dep/lookup.h"\nnamespace legacy { template<class T> struct X { struct Inner; }; }\ntemplate<class T> struct X<T>::Inner { int value = 7; };\nint main() { return X<int>::Inner{}.value; }\n'},
 'spec':{**D,'m.cpp':'#include "dep/lookup.h"\nnamespace legacy { namespace d { template<class T> struct X { int v = 1; }; } }\ntemplate<> struct d::X<int> { int v = 7; };\nint main() { return d::X<int>{}.v; }\n'},
}
