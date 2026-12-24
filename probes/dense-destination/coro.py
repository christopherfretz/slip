P={}
def add(n,pre,own,main='int main() { return 0; }\n',dep=True):
    f={'m.cpp':('#include "dep/d.h"\n' if dep else '')+pre+own+main}
    if dep: f['dep/d.h']='#pragma once\nnamespace acme { struct Q {}; }\n'
    P[n]=dict(files=f,min=20)
L=lambda s:'namespace legacy {\n'+s+'\n}\n'
CO='#include <coroutine>\n'
V=L('struct X { struct promise_type { X get_return_object() { return {}; } std::suspend_never initial_suspend() { return {}; } std::suspend_never final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {} }; };')
add('k1 only the header, one struct',CO,L('struct S {};'))
add('k2 a promise type, no coroutine',CO,V)
add('k3 a coroutine, co_return',CO,V+L('inline X c() { co_return; }'))
add('k4 a coroutine that is called',CO,V+L('inline X c() { co_return; }'),'int main() { legacy::c(); return 0; }\n')
add('k5 handle of the moved promise',CO,L('struct P {};\ninline std::coroutine_handle<P> h;'))
add('k6 compare two handles <=>',CO,L('inline bool g(std::coroutine_handle<> a, std::coroutine_handle<> b) { return (a <=> b) < 0; }'))
add('k7 defaulted <=> of a moved class','#include <compare>\n',L('struct S { int v = 0; auto operator<=>(const S &) const = default; };\ninline bool g() { return (S() <=> S()) < 0; }'))
add('k8 compare_three_way of a moved class','#include <compare>\n',L('struct S { int v = 0; auto operator<=>(const S &) const = default; };\ninline bool g() { return std::compare_three_way()(S(), S()) < 0; }'))
add('k9 pointers <=> of a moved class','#include <compare>\n',L('struct S {};\ninline bool g(S *a, S *b) { return (a <=> b) < 0; }'))
add('k10 common category of two','#include <compare>\n',L('struct S {};\ninline std::common_comparison_category_t<std::strong_ordering, std::strong_ordering> g() { return std::strong_ordering::equal; }'))
add('k11 defaulted <=> with two members','#include <compare>\n',L('struct S { int v = 0; double d = 0; auto operator<=>(const S &) const = default; };\ninline bool g() { return (S() <=> S()) < 0; }'))
add('k12 as k3, no read-only file',CO,V+L('inline X c() { co_return; }'),dep=False)
add('k13 string of a moved class','#include <string>\n',L('struct S { std::string s; };\ninline bool g(S a, S b) { return a.s < b.s; }'))
add('k14 as k13, <=>','#include <string>\n',L('struct S { std::string s; auto operator<=>(const S &) const = default; };\ninline bool g(S a, S b) { return a < b; }'))
add('k15 vector <=> of a moved class','#include <vector>\n',L('struct S { int v = 0; auto operator<=>(const S &) const = default; };\ninline bool g(std::vector<S> a, std::vector<S> b) { return a < b; }'))
