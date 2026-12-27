"""Candidates that are no templates: converting to their parameter instantiates a class and records no deduction. Same layout as twins.py; `sat`/`call` twins need no unsatisfied check (main's own state)."""
P={}
CH='template <class T> concept C = requires (T t) { hit(t); };\n'
def adl(n,mach,cand,rest,old='inline int hit(int*) { return 1; }'): P['adl_'+n]=(mach+CH+'namespace legacy { %s }\nnamespace acme { %s }\n'%(old,cand),'namespace legacy { struct E { int v; }; }\n'+rest)
def own(n,mach,cand,rest,old='inline int hit(int*) { return 1; }'): P['own_'+n]=(mach+'namespace legacy { %s }\nnamespace acme { %s }\n'%(old,cand),'namespace legacy { struct E { int v; }; '+CH.strip()+' }\n'+rest.replace('C<','legacy::C<'))
def both(*a,**k): adl(*a,**k); own(*a,**k)
TAG='struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n'
PRE='static_assert(!C<legacy::E>);\n'; IC='inline int hit(const Inj<int>&) { return 1; }'
both('ctl','template <class T> struct Box { };\n','inline int hit(const Box<int>&) { return 1; }',PRE+'int main() { return C<legacy::E> ? 50 : 7; }\n')
BC='int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n'
both('conv_bcp',TAG,IC,PRE+BC)
both('conv_bcp_t',TAG,IC,PRE+'template <class T> int g() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\nint main() { return g<Tag>(); }\n')
both('conv_bcp_two',TAG,IC,PRE+'int k() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\nint z = sizeof(Inj<int>);\nint main() { return k(); }\n')
both('conv_req',TAG,IC,PRE+'template <int> struct I { };\ntemplate <class T> int g() { if constexpr (requires { typename I<flag(T{})>; }) return 50; else return 7; }\nint main() { return g<Tag>(); }\n')
# the friend is defined later in both; what differs is whether a variable before it is initialized as a constant
INIT='extern int late; inline int early();\n'
both('conv_init',TAG,IC,PRE+'extern int late; int look() { return late; }\nint early = look();\nint late = flag(Tag{});\nint z = sizeof(Inj<int>);\nint main() { return early == 0 ? 7 : 50; }\n')
both('conv_init_c',TAG,IC,PRE+'int arr() { return 0; }\nextern const int late; int look() { return late; }\nint early = look();\nconst int late = flag(Tag{});\nint z = sizeof(Inj<int>);\nint main() { return early == 0 ? 7 : 50; }\n')
both('conv_ref',TAG,'inline int hit(const Inj<int>&) { return 1; }',PRE+BC)
both('conv_base',TAG+'template <class T> struct Der : Inj<T> { };\n','inline int hit(const Der<int>&) { return 1; }',PRE+BC)
both('conv_op',TAG,'inline int hit(int, const Inj<int>&) { return 1; } inline int hit(const Inj<int>&) { return 1; }',PRE+BC)
# operators and other names instead of a call
P['adl_plus_bcp']=(TAG+'template <class T> concept C = requires (T t) { t + 1; };\nnamespace legacy { }\nnamespace acme { inline int operator+(const Inj<int>&, int) { return 1; } }\n','namespace legacy { struct E { int v; }; }\n'+PRE+BC)
P['adl_range_bcp']=(TAG+'template <class T> concept C = requires (T t) { begin(t); };\nnamespace legacy { }\nnamespace acme { inline int begin(const Inj<int>&) { return 1; } }\n','namespace legacy { struct E { int v; }; }\n'+PRE+BC)
# a qualified name inside the check, another namespace after the move
P['own_member_bcp']=(TAG+'namespace legacy { template <class T> struct Tr { }; }\nnamespace acme { template <class T> struct Tr { Inj<T> i; }; }\n','namespace legacy { template <class T> concept C = requires { typename Tr<T>::type; }; struct E { }; }\n'+PRE.replace('C<','legacy::C<')+BC)
# main's own state: no unsatisfied check at all
P['call_bcp']=(TAG+'namespace legacy { }\nnamespace acme { inline int hit(const Inj<int>&) { return 1; } }\ninline int hit(...) { return 0; }\n','namespace legacy { struct E { int v; }; }\ntemplate <class T> int u(T t) { return hit(t); }\nint x = u(legacy::E{});\n'+BC)
P['call_plain_bcp']=(TAG+'namespace legacy { }\nnamespace acme { inline int hit(const Inj<int>&) { return 1; } }\nstruct A { template <class T> A(T) { } };\ninline int hit(A) { return 0; }\n','namespace legacy { struct E { int v; }; }\nint x = hit(legacy::E{});\n'+BC)
P['sat_bcp']=(TAG+'template <class T> concept S = requires (T t) { hit(t); };\nnamespace legacy { }\nnamespace acme { inline int hit(const Inj<int>&) { return 1; } }\nstruct B { }; inline int hit(B) { return 0; }\n','namespace legacy { struct E : B { int v; }; }\nstatic_assert(S<legacy::E>);\n'+BC)
