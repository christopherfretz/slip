import subprocess,re,sys
K='$BUILD/target/f7ck/debug/kiln'
H='''template <class T> inline constexpr bool is_ref_v = __is_reference(T);
template <class B, class D> inline constexpr bool is_base_of_v = __is_base_of(B, D);
template <bool, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool, class A, class B> struct pick { using type = A; };
template <class A, class B> struct pick<false, A, B> { using type = B; };
struct no {};
template <class... T> struct all { static constexpr bool value = true; };
struct raw_ostream {};
template <class O, class T> typename enable_if<!is_ref_v<O> && is_base_of_v<raw_ostream, O>, O &&>::type operator<<(O &&, const T &);
'''
E='inline const SD &operator<<(const SD &d, const char *) { return d; }\nvoid f(const DB &d) { d << "x"; }\n'
FN='template <class T> struct Box { template <class U> static constexpr bool can() { return __is_assignable(T &, U); } Box &operator=(typename pick<can<const T &>(), const Box &, const no &>::type); };\n'
VAL=FN.replace('can<const T &>()','(sizeof(T) > 1)')
AND='''namespace d { template <class T, class...> using first = T; template <bool b> struct bc { static constexpr bool value = b; };
template <class... B> auto and_fn(int) -> first<bc<true>, typename enable_if<bool(B::value), int>::type...>; template <class... B> auto and_fn(...) -> bc<false>; }
template <class T, class U> struct is_as : d::bc<__is_assignable(T, U)> {};
template <class... B> struct And : decltype(d::and_fn<B...>(0)) {};
template <class T> struct Box { template <class U> static constexpr bool can() { return And<is_as<T &, U>>::value; } Box &operator=(typename pick<can<const T &>(), const Box &, const no &>::type); };
'''
SM=AND.replace('Box &operator=(typename pick<can<const T &>(), const Box &, const no &>::type);','typename pick<can<const T &>(), int, char>::type m;')
P={
 'fn-nested':H+FN+'struct SD { struct A { Box<int> t; }; }; struct DB : SD {};\n'+E,
 'val-nested':H+VAL+'struct SD { struct A { Box<int> t; }; }; struct DB : SD {};\n'+E,
 'and-nested':H+AND+'struct SD { struct A { Box<int> t; }; }; struct DB : SD {};\n'+E,
 'and-member':H+AND+'struct SD {}; struct DB : SD { Box<int> t; };\n'+E,
 'and-base':H+AND+'struct SD {}; struct DB : SD, Box<int> {};\n'+E,
 'and-pointer':H+AND+'struct SD {}; struct DB : SD { Box<int> *t; };\n'+E,
 'and-datamember':H+SM+'struct SD {}; struct DB : SD { Box<int> t; };\n'+E,
 'and-unrelated':H+AND+'struct SD {}; struct DB : SD {}; Box<int> t;\n'+E,
}
if __name__=='__main__':
  for n,src in P.items():
    if sys.argv[1:] and n not in sys.argv[1:]: continue
    open(f'$BUILD/f7/fe/s-{n}.cpp','w').write(src)
    for s,l in (('17','19'),('17','22'),('20','22'),('23','22')):
        o=subprocess.run([K,'-std=c++'+s,'-fclang-compat='+l,'-fsyntax-only','-fkiln-written-refs','-fkiln-written-ref-keys','-fkiln-dump-written-refs','-x','c++','-'],input=src,capture_output=True,text=True)
        r=[m.group(1) for m in re.finditer(r'^keys  key=deduce:operator<<.*?<const DB &, char\[2\]>#signature/e\d+ ((?:rows|unacc|delegation=var).*)',o.stdout,re.M)]
        print(n,s,l,'rc',o.returncode,' '.join(x for x in o.stderr.split('\n') if 'error' in x)[:160],'|',' ; '.join(r)[:170])
