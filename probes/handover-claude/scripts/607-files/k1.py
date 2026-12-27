"""kind 1: defaulted comparisons. Two operators of one signature, a:: and b::, found by unqualified lookup through directives at the top."""
P={}
CMP='''namespace std { struct strong_ordering { int v; static const strong_ordering less, equal, greater;
 friend constexpr bool operator==(strong_ordering x, strong_ordering y) = default;
 friend constexpr bool operator==(strong_ordering x, decltype(nullptr)) { return x.v == 0; }
 friend constexpr bool operator<(strong_ordering x, decltype(nullptr)) { return x.v < 0; }
 friend constexpr bool operator!=(strong_ordering x, decltype(nullptr)) { return x.v != 0; } };
 inline constexpr strong_ordering strong_ordering::less{-1}; inline constexpr strong_ordering strong_ordering::equal{0}; inline constexpr strong_ordering strong_ordering::greater{1}; }
'''
DIR='namespace a { } namespace b { } using namespace a; using namespace b;\n'
H='namespace e { struct E { int v; }; enum class N { x }; }\n'+DIR
def op(ns,ty,o,body,ret='bool'): return 'namespace %s { inline %s operator%s(const %s&, const %s&) { return %s; } }\n'%(ns,ret,o,ty,ty,body)
A,B=op('a','e::E','==','true'),op('b','e::E','==','false')
EQ='bool operator==(const L&) const = default;'; R='return L{} == L{} ? 7 : 50;'
def eq(n,use,H=H,A=A,B=B,std='c++20'): P['eq_'+n]=(H,A,B,use+'\n',std)
eq('ns','struct L { e::E x; %s };\nint g() { %s }'%(EQ,R))
eq('ns_base','struct L : e::E { %s };\nint g() { %s }'%(EQ,R))
eq('ns_array','struct L { e::E x[2]; %s };\nint g() { %s }'%(EQ,R))
eq('ns_unused_at_ne','struct L { e::E x; %s };\nint g() { return L{} != L{} ? 50 : 7; }'%EQ)
eq('ns_constexpr_value','struct L { e::E x; %s };\nint g() { constexpr bool v = L{} == L{}; return v ? 7 : 50; }'%EQ,A=A.replace('inline','constexpr'),B=B.replace('inline','constexpr'))
eq('friend','struct L { e::E x; friend bool operator==(const L&, const L&) = default; };\nint g() { %s }'%R)
eq('friend_byvalue','struct L { e::E x; friend bool operator==(L, L) = default; };\nint g() { %s }'%R)
eq('outside_member','struct L { e::E x; bool operator==(const L&) const; };\ninline bool L::operator==(const L&) const = default;\nint g() { %s }'%R)
eq('outside_friend','struct L { e::E x; friend bool operator==(const L&, const L&); };\ninline bool operator==(const L&, const L&) = default;\nint g() { %s }'%R)
eq('nested_class','struct O { struct L { e::E x; %s }; };\nint g() { return O::L{} == O::L{} ? 7 : 50; }'%EQ)
eq('outer_uses_member','struct I { e::E x; bool operator==(const I&) const = default; }; struct L { I i; %s };\nint g() { %s }'%(EQ,R))
eq('class_tmpl','template<class T> struct L { T x; bool operator==(const L&) const = default; };\nint g() { return L<e::E>{} == L<e::E>{} ? 7 : 50; }')
eq('class_tmpl_nondep','template<class T> struct L { e::E x; T y; bool operator==(const L&) const = default; };\nint g() { return L<int>{} == L<int>{} ? 7 : 50; }')
eq('class_tmpl_expl_inst','template<class T> struct L { e::E x; T y; bool operator==(const L&) const = default; };\ntemplate struct L<int>;\nint g() { return L<int>{} == L<int>{} ? 7 : 50; }')
eq('class_tmpl_expl_spec','template<class T> struct L; template<> struct L<int> { e::E x; bool operator==(const L&) const = default; };\nint g() { return L<int>{} == L<int>{} ? 7 : 50; }')
# local classes
eq('local','int g() { struct L { e::E x; %s }; %s }'%(EQ,R))
eq('local_base','int g() { struct L : e::E { %s }; %s }'%(EQ,R))
eq('local_ne','int g() { struct L { e::E x; %s }; return L{} != L{} ? 50 : 7; }'%EQ)
eq('local_constexpr_value','int g() { struct L { e::E x; constexpr %s }; constexpr bool v = L{} == L{}; return v ? 7 : 50; }'%EQ,A=A.replace('inline','constexpr'),B=B.replace('inline','constexpr'))
eq('local_nested','int g() { struct O { struct L { e::E x; %s }; }; using L = O::L; %s }'%(EQ,R))
eq('local_in_lambda','int g() { return [] { struct L { e::E x; %s }; %s }(); }'%(EQ,R))
eq('local_in_glambda','int g() { return [](auto) { struct L { e::E x; %s }; %s }(0); }'%(EQ,R))
eq('local_in_fn_tmpl','template<class T> int h() { struct L { T x; %s }; %s }\nint g() { return h<e::E>(); }'%(EQ,R))
eq('local_in_fn_tmpl_nondep','template<class T> int h() { struct L { e::E x; T y; %s }; %s }\nint g() { return h<int>(); }'%(EQ,R))
eq('local_in_method','struct O { int h() { struct L { e::E x; %s }; %s } };\nint g() { return O{}.h(); }'%(EQ,R))
eq('local_in_tmpl_method','template<class T> struct O { int h() { struct L { e::E x; T y; %s }; %s } };\nint g() { return O<int>{}.h(); }'%(EQ,R))
eq('local_returned','inline auto h() { struct L { e::E x; %s }; return L{}; }\nint g() { return h() == h() ? 7 : 50; }'%EQ)
eq('local_in_var_init','inline int v = [] { struct L { e::E x; %s }; %s }();\nint g() { return v; }'%(EQ,R))
eq('local_in_dmi','struct O { int v = [] { struct L { e::E x; %s }; %s }(); };\nint g() { return O{}.v; }'%(EQ,R))
eq('local_by_hand','int g() { struct L { e::E x; bool operator==(const L& o) const { return x == o.x; } }; %s }'%R)
# <=> and the implicit ==
HC=CMP+H; SO='std::strong_ordering'
HE=CMP+'namespace e { struct E { int v; bool operator==(const E&) const = default; }; }\n'+DIR
A3,B3=op('a','e::E','<=>',SO+'::equal',SO),op('b','e::E','<=>',SO+'::greater',SO)
SP='std::strong_ordering operator<=>(const L&) const = default;'; SA='auto operator<=>(const L&) const = default;'
R3='return (L{} <=> L{}) == nullptr ? 7 : 50;'; RL='return L{} > L{} ? 50 : 7;'.replace('L{} > L{}','nullptr != (L{} <=> L{})')
def c3(n,use,H=HE,A=A3,B=B3): P['c3_'+n]=(H,A,B,use+'\n')
for loc in (0,1):
    t='local' if loc else 'ns'; w=(lambda c,b:'int g() { %s\n%s }'%(c,b)) if loc else (lambda c,b:'%s\nint g() { %s }'%(c,b))
    c3(t,w('struct L { e::E x; %s };'%SP,R3)); c3(t+'_auto',w('struct L { e::E x; %s };'%SA,R3)); c3(t+'_base',w('struct L : e::E { %s };'%SP,R3))
    # the implicit == of a defaulted <=>: the operator== of the member is what changes
    c3(t+'_implicit_eq',w('struct L { e::E x; %s };'%SP,R),H=CMP+'namespace e { struct E { int v; std::strong_ordering operator<=>(const E&) const { return std::strong_ordering::equal; } }; }\n'+DIR,A=A,B=B)
    # synthesised from == and <
    c3(t+'_synth_lt',w('struct L { e::E x; %s };'%SP,'return (L{{1}} <=> L{{2}}) < nullptr ? 7 : 50;'),H=CMP+'namespace e { struct E { int v; }; }\nnamespace z { inline bool operator==(const e::E&, const e::E&) { return false; } } using namespace z;\n'+DIR,A=op('a','e::E','<','x.v < y.v').replace('&, const e::E&)','& x, const e::E& y)'),B=op('b','e::E','<','x.v > y.v').replace('&, const e::E&)','& x, const e::E& y)'))
    c3(t+'_synth_eq',w('struct L { e::E x; %s };'%SP,'return (L{{1}} <=> L{{2}}) == nullptr ? 7 : 50;'),H=CMP+'namespace e { struct E { int v; }; }\nnamespace z { inline bool operator<(const e::E& x, const e::E& y) { return x.v < y.v; } } using namespace z;\n'+DIR,A=A,B=B)
    # defaulted relational through <=> (secondary comparison)

# the same found by argument-dependent lookup (E derives from a class of each namespace): templates, and `= default` outside the class
HA='namespace a { struct T { }; } namespace b { struct T { }; }\nnamespace e { struct E : a::T, b::T { }; }\n'
def ad(n,use,**k): eq('adl_'+n,use,H=k.pop('H',HA),**k)
ad('outside_member','struct L { e::E x; bool operator==(const L&) const; };\ninline bool L::operator==(const L&) const = default;\nint g() { %s }'%R)
ad('outside_friend','struct L { e::E x; friend bool operator==(const L&, const L&); };\ninline bool operator==(const L&, const L&) = default;\nint g() { %s }'%R)
ad('class_tmpl','template<class T> struct L { T x; bool operator==(const L&) const = default; };\nint g() { return L<e::E>{} == L<e::E>{} ? 7 : 50; }')
ad('class_tmpl_nondep','template<class T> struct L { e::E x; T y; bool operator==(const L&) const = default; };\nint g() { return L<int>{} == L<int>{} ? 7 : 50; }')
ad('local_in_auto_tmpl','template<class T> auto h() { struct L { T x; %s }; %s }\nint g() { return h<e::E>(); }'%(EQ,R))
ad('local_in_auto_tmpl_nondep','template<class T> auto h() { struct L { e::E x; T y; %s }; %s }\nint g() { return h<int>(); }'%(EQ,R))
ad('local_in_glambda','int g() { return [](auto v) { struct L { decltype(v) x; %s }; %s }(e::E{}); }'%(EQ,R))
ad('local_in_auto_tmpl_method','template<class T> struct O { auto h() { struct L { T x; %s }; %s } };\nint g() { return O<e::E>{}.h(); }'%(EQ,R))
ad('local_tmpl_control','template<class T> auto h() { struct L { T x; bool operator==(const L& o) const { return x == o.x; } }; %s }\nint g() { return h<e::E>(); }'%R)
