"""A right program in which the operator that leaves was a candidate only: its conversion asked a type trait, and the trait's
substitutions are in the pre-image only."""
import runpy, os
B = runpy.run_path(os.path.dirname(os.path.abspath(__file__)) + '/programs.py')
W = '#pragma once\nnamespace other { struct W { int w = 1; }; inline int operator%(W, W) { return 7; } }\n'
TT = ('#pragma once\nnamespace stdx {\ntemplate <bool B> struct bc { static constexpr bool value = B; };\ntemplate <bool B, class T = void> struct enable_if {};\n'
      'template <class T> struct enable_if<true, T> { using type = T; };\ntemplate <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;\n'
      'template <class T, class... A> using ctor_impl = bc<__is_constructible(T, A...)>;\ntemplate <class T, class... A> struct ctor : ctor_impl<T, A...> {};\n'
      'struct Any { template <class T> Any(T) {} };\nstruct No { No(int *); };\n}\n')
STR = ('#pragma once\n#include "dep/tt.h"\n#include "dep/w.h"\nnamespace legacy {\nstruct Str {\n  int n = 0;\n'
       '  template <class T, class = stdx::enable_if_t<%s>> Str(T) {}\n};\ninline int operator%%(Str, Str) { return 11; }\n}\n')
T = '#pragma once\nnamespace legacy {\ntemplate <class T> int use(T t) { return t % t; }\n}\n'
P = {}
for n, c in (('yes', 'stdx::ctor<stdx::Any, T>::value'), ('no', 'stdx::ctor<stdx::No, T>::value'), ('plain', 'sizeof(T) == 4')):
    P['ok_ro_sub_' + n] = {'dep/w.h': W, 'dep/tt.h': TT, 'dep/use.h': T, 'own.h': STR % c + '#include "dep/use.h"\n', 'a.cpp': B['run']('return use(other::W());'), 'after': []}
OVL = '#include "tt.h"\nnamespace stdx {\ntemplate <class T> T &&val();\ntemplate <class...> using void_t = void;\n%s}\n'
def sub(name, dep, cond, w=W):
    P['ok_ro_sub_' + name] = {'dep/w.h': w, 'dep/tt.h': TT, 'dep/ov.h': '#pragma once\n' + OVL % dep, 'dep/use.h': T,
        'own.h': (STR % cond).replace('dep/tt.h', 'dep/ov.h') + '#include "dep/use.h"\n', 'a.cpp': B['run']('return use(other::W());'), 'after': []}
LESS = ('template <class T, class U, class = void> struct free_less : bc<true> {};\n'
        'template <class T, class U> struct free_less<T, U, void_t<decltype(operator<(val<T>(), val<U>()))>> : bc<false> {};\n')
sub('less', LESS, 'stdx::free_less<T, T>::value')
sub('less_has', LESS, '!stdx::free_less<T, T>::value', W.replace('} }', '} inline bool operator<(W, W) { return true; } }'))
sub('fn', 'template <bool A, bool C> struct both : bc<A && C> {};\ntemplate <class... B> auto and_fn(int) -> bc<(B::value && ...)>;\ntemplate <class... B> auto and_fn(...) -> bc<false>;\n'
    'template <class... B> struct all : decltype(and_fn<B...>(0)) {};\n', 'stdx::all<stdx::ctor<stdx::Any, T>, stdx::ctor<T, T>>::value')
sub('plainret', '', 'stdx::ctor<T, const T &>::value')
for p in P.values():
    p.setdefault('opts', ['--closed-world']); p.setdefault('cc', ['clang++-19', 'g++-13'])
