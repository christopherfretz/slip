"""question 1: an observer accepted by outcome (wp342/c1-control) plus one derived_changed row from a gained overload in an instantiated template."""
import pathlib
D=pathlib.Path('$BUILD/wt/607/crates/slip_cli/tests/wrong-images/wp342/c1-control')
pre=(D/'pre/a.cpp').read_text(); post=(D/'post/a.cpp').read_text(); rule=(D/'rule').read_text().strip()
A='namespace m { struct E { int v; }; template<class T> inline int f(const T&) { return 0; } }\n'
B=lambda ns:'namespace %s { inline int f(const m::E&) { return 43; } }\n'%ns
U='template<class T> int hh(T x) { return f(x); }\n'
def mn(t): return t.replace('int main() { return ','int main() { return hh(m::E{}) + ') if 'int main() { return ' in t else t.replace('int main()','int main2()')+'int main() { return hh(m::E{}) + main2(); }\n'
P={'control':dict(pre=pre,post=post,rule=rule,std='c++17'),
 'control_call':dict(pre=mn(A+B('n')+U+pre),post=mn(A+B('n')+U+post),rule=rule,std='c++17'),
 'derived_changed':dict(pre=mn(A+B('n')+U+pre),post=mn(A+B('m')+U+post),rule=rule+'\nrelocate n => ::m\nexisting m::E\nexisting template <class> int m::f(const type-parameter-0-0 &)',std='c++17')}
