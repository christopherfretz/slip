"""ctad.py (WP-673): a class template with a parameter of a deduced class type, names itself. right-*, wrong twins"""
FIX='template <class T> struct Fix { T d; constexpr Fix(T v) : d(v) { } };\n'
W='template <Fix X> struct W { using t = W; static int g() { return sizeof(X.d); } };\n'
S='namespace legacy { struct E { int v; constexpr operator long() const { return v; } }; }\n'
G='template <class T> struct Fix { T d; constexpr Fix(T v) : d(v) { } template <class U> constexpr Fix(U v) : d(v) { } };\n'
OV='constexpr int pick(...) { return 7; }\n'
P={}
P['right']=('',FIX+'template <Fix X> struct W { using t = W; static int g() { return X.d; } };\nnamespace legacy { inline int f() { return W<Fix<int>(7)>::g(); } }\nint main() { return legacy::f(); }\n')
P['right-written']=('',P['right'][1].replace('using t = W;','using t = W<X>;'))
P['right-deduced']=('',P['right'][1].replace('W<Fix<int>(7)>','W<7>'))
P['right-whole']=('','namespace legacy {\n'+FIX+'template <Fix X> struct W { using t = W; int g() const; };\ntemplate <Fix X> int W<X>::g() const { return X.d; }\ninline int f() { return W<7>{}.g(); }\n}\nint main() { return legacy::f(); }\n')
# the argument of the use is found by its class: another type is deduced
P['use']=(FIX+W+OV+'namespace legacy { }\nnamespace acme { template <class T> constexpr long pick(const T&) { return 7; } }\n',S+'int main() { return W<pick(legacy::E{1})>::g() == 4 ? 7 : 50; }\n')
P['use-type']=(FIX+W+OV+'namespace legacy { }\nnamespace acme { template <class T> constexpr long pick(const T&) { return 7; } }\n',S+'template <class T, class U> struct same { static constexpr bool v = false; }; template <class T> struct same<T, T> { static constexpr bool v = true; };\nint main() { return same<W<pick(legacy::E{1})>::t, W<Fix<int>(7)>>::v ? 7 : 50; }\n')
# another deduction guide is chosen
GD='template <class T> concept Hit = requires (T t) { hit(t); };\ntemplate <Hit T> Fix(T) -> Fix<long>;\n'
for n,w in(('guide',W),('guide-member','template <Fix X> struct W { static constexpr int k = sizeof(X.d); int g0() const { return k; } static int g() { return W{}.g0(); } };\n')):
    P[n]=(G+GD+w+'namespace legacy { }\nnamespace acme { template <class T> int hit(T) { return 1; } }\n',S+'int main() { return W<legacy::E{7}>::g() == 4 ? 7 : 50; }\n')
P['guide-atom']=(G+'template <class T> constexpr int is(...) { return 0; }\ntemplate <class T> constexpr auto is(int) -> decltype(hit(T{}), 1) { return 1; }\ntemplate <class T, int = 1 / is<T>(0)> Fix(T) -> Fix<long>;\n'+W+P['guide'][0].split(W)[-1],P['guide'][1])
# the parameter's type names another template
P['own-name']=(FIX+'namespace legacy { }\nnamespace acme { template <class T> struct Fix { long d; constexpr Fix(T v) : d(v) { } }; }\n','namespace legacy { '+W.strip()+' }\nint main() { return legacy::W<7>::g() == 4 ? 7 : 50; }\n')
