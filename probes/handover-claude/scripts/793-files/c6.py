exec(open('$BUILD/793-scratch/c2.py').read())
S={}
OPTD='struct Opt { int d; };\n'
def two(n,body,use,go):   # the names live in `other`; `acme` is open in the dependency; partial move
    one('f_'+n,h(ns('other',body),ns('acme',OPTD)),ns('legacy',use+TOK+go),MAIN2,own_c_cpp=OPT)
    one('g_'+n,h(ns('acme',body+OPTD)),ns('legacy',use.replace('other::','acme::')+TOK+go),MAIN2,own_c_cpp=OPT)
two('call','template <class T> int get(const T &v) { return v.kind; }\n','using other::get;\n','template <class T> int go(const T &v) { return legacy::get(v); }\n')
two('over','template <class T> int get(const T &v) { return v.kind; }\ntemplate <class T> int get(const T *v) { return 9; }\n','using other::get;\n','template <class T> int go(const T &v) { return legacy::get(v) + legacy::get(&v); }\n')
two('type','struct Box { int b = 2; };\n','using other::Box;\n','template <class T> int go(const T &v) { legacy::Box x; return v.kind + x.b; }\n')
two('tmpl','template <class T> struct Box { int b = 2; };\n','using other::Box;\n','template <class T> int go(const T &v) { legacy::Box<T> x; return v.kind + x.b; }\n')
two('base','template <class T> struct Box { int b = 2; };\n','using other::Box;\n','template <class T> struct D : legacy::Box<T> {};\ntemplate <class T> int go(const T &v) { D<T> x; return v.kind + x.b; }\n')
two('vart','template <class T> constexpr int num = 2;\n','using other::num;\n','template <class T> int go(const T &v) { return v.kind + legacy::num<T>; }\n')
two('conc','template <class T> concept Big = sizeof(T) >= 1;\n','using other::Big;\n','template <class T> int go(const T &v) { return v.kind + (legacy::Big<T> ? 1 : 0); }\n')
two('concp','template <class T> concept Big = sizeof(T) >= 1;\n','using other::Big;\n','template <legacy::Big T> int go(const T &v) { return v.kind; }\n')
two('addr','inline int get(int a) { return a; }\n','using other::get;\n','template <class T> int go(const T &v) { int (*p)(int) = &legacy::get; return p(v.kind); }\n')
two('dir','template <class T> int get(const T &v) { return v.kind; }\n','using other::get;\nusing namespace other;\n','template <class T> int go(const T &v) { return legacy::get(v); }\n')
