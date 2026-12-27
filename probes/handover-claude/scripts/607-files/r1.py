"""kind 1 at run level: llvm::sys -> llvm::msys, a partial move (policy `stay`), a competing template in fb."""
P={}; R=('llvm::sys','llvm::msys')
def one(n,src,pol=None,rule=R,**k): P[n]=(rule,{'m.cpp':src+'int main() { return g(); }\n',**({'POLICY':pol} if pol else {}),**k})
E='struct E { int v; };\nnamespace fb { template<class T> inline bool operator==(const T&, const T&) { return false; } }\n'
N='namespace llvm { namespace sys { inline bool operator==(const E&, const E&) { return true; } inline int s() { return 4; } } }\n'; ST='stay llvm::sys::s\n'
EQ='bool operator==(const L&) const = default;'; RT='return L{} == L{} ? 7 : 50;'
# (d) through a directive that keeps naming the old namespace, which `s` keeps alive
D='using namespace fb; using namespace llvm::sys; '
one('dir_local',E+N+'int g() { %sstruct L { E e; %s }; %s }\n'%(D,EQ,RT),ST)
one('dir_ns_class',E+N+D+'\nstruct L { E e; %s };\nint g() { %s }\n'%(EQ,RT),ST)
one('dir_ns_local',E+N+D+'\nint g() { struct L { E e; %s }; %s }\n'%(EQ,RT),ST)
one('dir_ns_friend',E+N+D+'\nstruct L { E e; friend bool operator==(const L&, const L&) = default; };\nint g() { %s }\n'%RT,ST)
one('dir_control',E+N+'int g() { %sreturn E{} == E{} ? 7 : 50; }\n'%D,ST)
one('dir_w',E+N+'namespace w { %s\nstruct L { E e; %s }; }\nint g() { return w::L{} == w::L{} ? 7 : 50; }\n'%(D,EQ),ST)
# lexically: the user lives in a namespace inside the moved one, and stays
IN='namespace llvm { namespace sys { %s\nint s() { %s } } }\nint g() { return llvm::sys::s(); }\n'
EF='struct E { int v; };\ntemplate<class T> inline bool operator==(const T&, const T&) { return false; }\nnamespace llvm { namespace sys { inline bool operator==(const E&, const E&) { return true; } } }\n'
one('in_stay_local',EF+IN%('','struct L { E e; %s }; %s'%(EQ,RT)),ST)
one('in_stay_class',EF+IN%('struct L { E e; %s };'%EQ,RT),ST+'stay llvm::sys::L\n')
# argument-dependent lookup: the class stays, its operator moves
A='namespace fb { struct B { }; template<class T> inline bool operator==(const T&, const T&) { return false; } }\nnamespace llvm { namespace sys { struct E : fb::B { }; inline bool operator==(const E&, const E&) { return true; } } }\n'; SE='stay llvm::sys::E\n'
one('adl_class',A+'struct L { llvm::sys::E e; %s };\nint g() { %s }\n'%(EQ,RT),SE)
one('adl_local',A+'int g() { struct L { llvm::sys::E e; %s }; %s }\n'%(EQ,RT),SE)
one('adl_tmpl',A+'template<class T> struct L { T e; %s };\nint g() { return L<llvm::sys::E>{} == L<llvm::sys::E>{} ? 7 : 50; }\n'%EQ,SE)
one('adl_control',A+'int g() { return llvm::sys::E{} == llvm::sys::E{} ? 7 : 50; }\n',SE)
one('adl_outside',A+'struct L { llvm::sys::E e; bool operator==(const L&) const; };\ninline bool L::operator==(const L&) const = default;\nint g() { %s }\n'%RT,SE)
# gained: the moved operator enters a namespace where it is found, and is better than what was found
G='struct E { int v; };\nnamespace llvm { namespace msys { template<class T> inline bool operator==(const T&, const T&) { return true; } } namespace sys { inline bool operator==(const E&, const E&) { return false; } } }\n'
one('gain_class',G+'using namespace llvm::msys;\nstruct L { E e; %s };\nint g() { %s }\n'%(EQ,RT))
one('gain_local',G+'int g() { using namespace llvm::msys; struct L { E e; %s }; %s }\n'%(EQ,RT))
one('gain_lex_class','struct E { int v; };\nnamespace llvm { namespace sys { inline bool operator==(const E&, const E&) { return false; } }\nnamespace msys { template<class T> inline bool operator==(const T&, const T&) { return true; } struct L { E e; %s }; } }\nint g() { using llvm::msys::L; %s }\n'%(EQ,RT))
one('gain_lex_local','struct E { int v; };\nnamespace llvm { namespace sys { inline bool operator==(const E&, const E&) { return false; } }\nnamespace msys { template<class T> inline bool operator==(const T&, const T&) { return true; } inline int k() { struct L { E e; %s }; %s } } }\nint g() { return llvm::msys::k(); }\n'%(EQ,RT))
# right twins: the whole namespace moves
one('right_local',E+N+'int g() { %sstruct L { E e; %s }; %s }\n'%(D,EQ,RT))
one('right_ns_class',E+N+D+'\nstruct L { E e; %s };\nint g() { %s }\n'%(EQ,RT))
one('right_adl',A+'struct L { llvm::sys::E e; %s };\nint g() { %s }\n'%(EQ,RT))
one('right_adl_tmpl',A+'template<class T> struct L { T e; %s };\nint g() { return L<llvm::sys::E>{} == L<llvm::sys::E>{} ? 7 : 50; }\n'%EQ)
# written operators in the same shape, C++17: what the gate does with a derived finding when the token IS written
def o17(n,src): one(n,src,STD='c++17')
o17('gain17_control',G+'using namespace llvm::msys;\nint g() { return E{} == E{} ? 7 : 50; }\n')
o17('gain17_fn_tmpl',G+'using namespace llvm::msys;\ntemplate<class T> int h(T a) { E x{}; return x == x ? 7 : 50; }\nint g() { return h(0); }\n')
o17('gain17_fn_tmpl_dep',G+'using namespace llvm::msys;\ntemplate<class T> int h(T x) { return x == x ? 7 : 50; }\nint g() { return h(E{}); }\n')
o17('gain17_tmpl_method',G+'using namespace llvm::msys;\ntemplate<class T> struct O { T x; int h() { return x == x ? 7 : 50; } };\nint g() { return O<E>{}.h(); }\n')
o17('gain17_glambda',G+'using namespace llvm::msys;\nint g() { return [](auto x) { return x == x ? 7 : 50; }(E{}); }\n')
one('gain_tmpl',G+'using namespace llvm::msys;\nnamespace fbx { }\ntemplate<class T> struct L { T e; %s };\nint g() { return L<E>{} == L<E>{} ? 7 : 50; }\n'%EQ)
one('gain_outside','namespace llvm { namespace msys { struct E { int v; }; template<class T> inline bool operator==(const T&, const T&) { return true; } } namespace sys { inline bool operator==(const msys::E&, const msys::E&) { return false; } } }\nstruct L { llvm::msys::E e; bool operator==(const L&) const; };\ninline bool L::operator==(const L&) const = default;\nint g() { %s }\n'%RT)
one('gain_adl_class','namespace llvm { namespace msys { struct E { int v; }; template<class T> inline bool operator==(const T&, const T&) { return true; } } namespace sys { inline bool operator==(const msys::E&, const msys::E&) { return false; } } }\nstruct L { llvm::msys::E e; %s };\nint g() { %s }\n'%(EQ,RT))
one('gain_adl_local','namespace llvm { namespace msys { struct E { int v; }; template<class T> inline bool operator==(const T&, const T&) { return true; } } namespace sys { inline bool operator==(const msys::E&, const msys::E&) { return false; } } }\nint g() { struct L { llvm::msys::E e; %s }; %s }\n'%(EQ,RT))
C3='namespace std { struct strong_ordering { int v; static const strong_ordering less, equal, greater; friend constexpr bool operator==(strong_ordering x, decltype(nullptr)) { return x.v == 0; } }; inline constexpr strong_ordering strong_ordering::less{-1}; inline constexpr strong_ordering strong_ordering::equal{0}; inline constexpr strong_ordering strong_ordering::greater{1}; }\n'
G3=C3+'struct E { int v; bool operator==(const E&) const = default; };\nnamespace llvm { namespace msys { template<class T> inline std::strong_ordering operator<=>(const T&, const T&) { return std::strong_ordering::equal; } } namespace sys { inline std::strong_ordering operator<=>(const E&, const E&) { return std::strong_ordering::less; } } }\n'
SP='std::strong_ordering operator<=>(const L&) const = default;'
one('gain3_class',G3+'using namespace llvm::msys;\nstruct L { E e; %s };\nint g() { return (L{} <=> L{}) == nullptr ? 7 : 50; }\n'%SP)
one('gain3_local',G3+'int g() { using namespace llvm::msys; struct L { E e; %s }; return (L{} <=> L{}) == nullptr ? 7 : 50; }\n'%SP)
one('gain3_implicit_eq',C3+'struct E { int v; std::strong_ordering operator<=>(const E&) const { return std::strong_ordering::equal; } };\n'+G.split('\n',1)[1]+'using namespace llvm::msys;\nstruct L { E e; %s };\nint g() { %s }\n'%(SP,RT))
