import os,subprocess as sp
MAIN='namespace legacy {\nbool right00();\n}\nextern "C" int puts(const char *);\nint main() {\n  int bad = 7;\n  if (!legacy::right00()) { puts("print-conversion"); bad = 50; }\n  return bad;\n}\n'
HD='#include <algorithm>\n#include <iterator>\n#include <sstream>\n'
def unit(cls,body,own=True):
    pr='inline std::ostream &operator<<(std::ostream &o, const Arg00 &a) { return o << "v" << a.v; }\n' if own else ''
    return HD+'#include "dep/dep.h"\n\nnamespace legacy {\n'+cls+'\n'+pr+'bool right00() { Arg00 a, b; a.v = 1; b.v = 2; return '+body+'; }\n}\n'
CP='[&] { std::ostringstream s; std::copy(&a, &a + 1, std::ostream_iterator<Arg00>(s)); return s.str() == "%s"; }()'
C0='struct Arg00 { int v = 0; operator int() const { return 0; } };'
B='#pragma once\n#include <concepts>\n#include <iterator>\n#include <ranges>\n#include <ostream>\nnamespace legacy { }\n'
T={
# concept of the library: an operator== in the new root only
'eq':(B+'namespace acme { template <class T> requires std::is_class_v<T> bool operator==(const T &, const T &) { return true; } }\n',unit('struct Arg00 { int v = 0; };',CP%'v1'+' && !std::equality_comparable<Arg00>')),
# conversion against operator<<
'print':(B+'namespace acme { template <class T> requires std::is_class_v<T> std::ostream &operator<<(std::ostream &o, const T &) { return o.put(\'x\'); } }\n',unit(C0,CP%'0',own=False)),
# range form: ranges::equal calls equal_to with a conversion against an operator==
'requal':(B+'namespace acme { template <class T> requires std::is_class_v<T> bool operator==(const T &, const T &) { return false; } }\n',unit(C0,CP%'v1'+' && std::ranges::equal(&a, &a + 1, &b, &b + 1)')),
# range form with ADL swap
'rswap':(B+'namespace acme { template <class T> requires std::is_class_v<T> void swap(T &, T &) { } }\n',unit(C0,CP%'v1'+' && (std::ranges::swap(a, b), a.v == 2)')),
# range access: begin/end in the new root only
'rrange':(B+'namespace acme { template <class T> requires std::is_class_v<T> int *begin(T &) { return nullptr; } template <class T> requires std::is_class_v<T> int *end(T &) { return nullptr; } }\n',unit(C0,CP%'v1'+' && !std::ranges::range<Arg00>')),
# iterator_traits: iter_move
'riter':(B+'namespace acme { template <class T> requires std::is_class_v<T> long iter_move(const T &) { return 0; } }\n',unit('struct Arg00 { int v = 0; operator int() const { return 0; } int operator*() const { return 0; } };',CP%'v1'+' && sizeof(std::iter_rvalue_reference_t<Arg00>) == sizeof(int)')),
}
if __name__=='__main__':
  for n,(d,u) in T.items():
    for ns in('src','img'):
        os.makedirs(f'{n}/{ns}/dep',exist_ok=True)
        f=(lambda s:s.replace('legacy','acme')) if ns=='img' else (lambda s:s)
        open(f'{n}/{ns}/dep/dep.h','w').write(d); open(f'{n}/{ns}/u00.cpp','w').write(f(u)); open(f'{n}/{ns}/m.cpp','w').write(f(MAIN))
    r=[]
    for ns in('src','img'):
      for std in('c++20','c++23'):
        for cc in('clang++-19','g++-13','g++-14'):
            x=sp.run([cc,'-std='+std,'-w',f'{n}/{ns}/u00.cpp',f'{n}/{ns}/m.cpp','-o','p'],capture_output=True,text=True)
            r.append('X '+[l for l in x.stderr.split('\n') if 'error' in l][0][-90:] if x.returncode else sp.run(['./p'],capture_output=True).returncode)
    print(n,r)
