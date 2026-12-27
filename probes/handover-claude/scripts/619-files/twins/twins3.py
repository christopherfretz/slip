"""The route without an unsatisfied check, in standard C++ only: whether `late` is initialized as a constant depends on whether the friend is defined before it."""
from twins2 import TAG,CH,P as Q
P={}
TAIL='extern int late; int look() { return late; }\nint early = look();\nint late = flag(Tag{});\nint z = sizeof(Inj<int>);\nint main() { return early == 0 ? 7 : 50; }\n'
C='inline int hit(const Inj<int>&) { return 1; }'
P['call_init']=(TAG+'namespace legacy { }\nnamespace acme { %s }\nstruct A { template <class T> A(T) { } };\ninline int hit(A) { return 0; }\n'%C,'namespace legacy { struct E { int v; }; }\nint x = hit(legacy::E{});\n'+TAIL)
P['call_t_init']=(TAG+'namespace legacy { }\nnamespace acme { %s }\nstruct A { template <class T> A(T) { } };\ninline int hit(A) { return 0; }\n'%C,'namespace legacy { struct E { int v; }; }\ntemplate <class T> int u(T t) { return hit(t); }\nint x = u(legacy::E{});\n'+TAIL)
P['sat_init']=(TAG+'template <class T> concept S = requires (T t) { hit(t); };\nnamespace legacy { }\nnamespace acme { %s }\nstruct B { }; inline int hit(B) { return 0; }\n'%C,'namespace legacy { struct E : B { int v; }; }\nstatic_assert(S<legacy::E>);\n'+TAIL)
P['ctor_init']=(TAG+'namespace legacy { }\nnamespace acme { inline int operator+(const Inj<int>&, int) { return 1; } }\nstruct A { template <class T> A(T) { } };\ninline int operator+(A, int) { return 0; }\n','namespace legacy { struct E { int v; }; }\nint x = legacy::E{} + 1;\n'+TAIL)
P['unsat_init']=Q['adl_conv_init']; P['unsat_own_init']=Q['own_conv_init']
P['ctl_init']=(P['call_init'][0].replace('const Inj<int>&','int*'),P['call_init'][1])
