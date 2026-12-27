"""facts for the fix of functions defaulted in a local class. x_*: k6d's scheme (two users exchange places, attempts equal), C++17. eq_*: kind 1's scheme, C++20.
r_*: right images in which what the defaulted function selects MOVES (relocate a => ::c)."""
from k6d import H,HC,F2,_F2,F3
from k1 import CMP
P={}
def x(n,mk,h=H,f2=None,std='c++17'):
    m='int g() { return u1(); }\nint main() { return g(); }\n'; f2=f2 or F2
    P['x_'+n]=dict(pre=h+mk('u1')+f2+mk('u2')+m,post=h+mk('u2')+f2+mk('u1')+m,rule='',std=std)
fn=lambda c:(lambda f:'int %s() { %s }\n'%(f,c))
D='struct L { M m; L() = default; }; L l; return l.m.v;'
# (a) the functions not yet tried
x('move_ctor',fn('struct L { M m; L() : m(1) { } L(L&&) = default; }; L l; L c(static_cast<L&&>(l)); return c.m.v;'),h=HC.replace('(U&)','(U&&)').replace('M(const M&) = default;','M(const M&) = default; M(M&) = default;'))
x('move_assign',fn('struct L { M m; L() : m(1) { } L& operator=(L&&) = default; }; L l, c; c = static_cast<L&&>(l); return c.m.v;'),h=HC.replace('(U&)','(U&&)'))
x('inheriting',fn('struct L : M { using M::M; }; L l; return l.v;'))
x('dtor',fn('int r = 0; { struct L { int& r; D d; ~L() = default; L(int& x) : r(x), d{x} { } }; L l(r); } return r;'),h=H+'struct D { int& r; ~D() { r = 7; } };\n')
# (c) places
x('lambda_default_arg',lambda f:'inline int h%s(int v = [] { %s }()) { return v; }\nint %s() { return h%s(); }\n'%(f,D,f,f))
x('var_init',lambda f:'inline int v%s = [] { %s }();\nint %s() { return v%s; }\n'%(f,D,f,f))
x('member_init',lambda f:'struct O%s { int v = [] { %s }(); };\nint %s() { return O%s{}.v; }\n'%(f,D,f,f))
x('static_member',lambda f:'struct O%s { inline static int v = [] { %s }(); };\nint %s() { return O%s::v; }\n'%(f,D,f,f))
x('method',lambda f:'struct O%s { int h() { %s } };\nint %s() { return O%s{}.h(); }\n'%(f,D,f,f))
x('nested_local',fn('struct K { int h() { %s } }; return K{}.h();'%D))
x('used_only_by_template',lambda f:('template<class T> auto mk%s() { T t; return t.m.v; }\nauto %s() { struct L { M m; L() = default; }; return mk%s<L>(); }\n'%(f,f,f)))
x('tmpl',lambda f:'template<class T> auto h%s() { %s }\nauto %s() { return h%s<int>(); }\n'%(f,D,f,f))
x('tmpl_implicit',lambda f:'template<class T> auto h%s() { struct L { M m; }; L l; return l.m.v; }\nauto %s() { return h%s<int>(); }\n'%(f,f,f))
x('glambda',fn('return [](auto) { %s }(0);'%D))
x('glambda_implicit',fn('return [](auto) { struct L { M m; }; L l; return l.m.v; }(0);'))
x('class_tmpl_method',lambda f:'template<class T> struct O%s { auto h() { %s } };\nauto %s() { return O%s<int>{}.h(); }\n'%(f,D,f,f))
x('var_tmpl',lambda f:'template<class T> inline int v%s = [] { %s }();\nauto %s() { return v%s<int>; }\n'%(f,D,f,f))
# (d) right images, what the function selects moves; each explicit in a local class, implicit in a local class, explicit at namespace scope
MM='namespace a { struct M { int v; M() : v(7) { } M(const M&) : v(7) { } M(M&&) : v(7) { } M& operator=(const M&) { v = 7; return *this; } M& operator=(M&&) { v = 7; return *this; } ~M() { } }; struct T { M m; }; }\n'
ALL='L() = default; L(const L&) = default; L(L&&) = default; L& operator=(const L&) = default; L& operator=(L&&) = default; ~L() = default;'
US='L l; L c(l); L d(static_cast<L&&>(c)); c = d; d = static_cast<L&&>(c); return d.%s;'
def r(n,h,use,std='c++17',ns='a',to='c'):
    import re
    pre=h+use+'int main() { return g(); }\n'; q=re.sub(r'\b%s\b'%ns,to,pre); P['r_'+n]=dict(pre=pre,post=q,rule='relocate %s => ::%s'%(ns,to),std=std)
for m,acc in (('a::M m;','m.v'),('a::T t;','t.m.v'),('a::M m[2];','m[1].v')):
    k=acc.replace('.','_').replace('[1]','_arr')
    r('expl_local_'+k,MM,'int g() { struct L { %s %s }; %s }\n'%(m,ALL,US%acc)); r('impl_local_'+k,MM,'int g() { struct L { %s }; %s }\n'%(m,US%acc))
    r('expl_ns_'+k,MM,'struct L { %s %s };\nint g() { %s }\n'%(m,ALL,US%acc))
    r('impl_tmpl_'+k,MM,'template<class T> int h() { struct L { %s }; %s }\nint g() { return h<int>(); }\n'%(m,US%acc)); r('expl_tmpl_'+k,MM,'template<class T> int h() { struct L { %s %s }; %s }\nint g() { return h<int>(); }\n'%(m,ALL,US%acc))
r('whole_expl','','namespace a { struct M { int v; M() : v(7) { } M(const M& o) : v(o.v) { } }; inline int k() { struct L { M m; L() = default; L(const L&) = default; }; L l; L c(l); return c.m.v; } }\nint g() { return a::k(); }\n')
r('whole_impl','','namespace a { struct M { int v; M() : v(7) { } M(const M& o) : v(o.v) { } }; inline int k() { struct L { M m; }; L l; L c(l); return c.m.v; } }\nint g() { return a::k(); }\n')
EQ='namespace a { struct M { int v; bool operator==(const M& o) const { return v == o.v; } bool operator<(const M& o) const { return v < o.v; } std::strong_ordering operator<=>(const M& o) const { return std::strong_ordering::equal; } }; }\n'
r('cmp_impl_local',CMP+EQ,'int g() { struct L { a::M m; std::strong_ordering operator<=>(const L&) const = default; }; L l{{1}}; return l == l ? 7 : 50; }\n',std='c++20')
r('cmp_expl_ns',CMP+EQ,'struct L { a::M m; std::strong_ordering operator<=>(const L&) const = default; bool operator==(const L&) const = default; };\nint g() { L l{{1}}; return (l == l) && !(l < l) ? 7 : 50; }\n',std='c++20')
r('cmp_expl_local',CMP+EQ,'int g() { struct L { a::M m; std::strong_ordering operator<=>(const L&) const = default; bool operator==(const L&) const = default; }; L l{{1}}; return (l == l) && !(l < l) ? 7 : 50; }\n',std='c++20')
r('noexcept_param',CMP+EQ,'int g() { struct L { a::M m; bool operator==(const L& o) const noexcept(noexcept(o.m == o.m)) = default; }; L l{{1}}; return l == l ? 7 : 50; }\n',std='c++20')
