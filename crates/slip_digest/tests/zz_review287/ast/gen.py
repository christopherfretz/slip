import sys
pre = open(sys.argv[1]).read()
P = "void *P"; PART = "void_t<typename T::X> *P"; A="P"; U="nullptr"
enc = {
 'Ordinary': ("struct Host {\n","};\n","","Host::","Host::"),
 'Template': ("template <class O> struct Host {\n","};\n","template <class O> ","Host<O>::","Host<int>::"),
 'Partial': ("template <class O> struct Host {};\ntemplate <class O> struct Host<O *> {\n","};\n","template <class O> ","Host<O *>::","Host<int *>::"),
 'NtInTmpl': ("template <class O> struct Outer { struct Host {\n","}; };\n","template <class O> ","Outer<O>::Host::","Outer<int>::Host::"),
 'Explicit': ("template <class O> struct Host;\ntemplate <> struct Host<int> {\n","};\n","","Host<int>::","Host<int>::"),
}
def src(e, place):
    o,c,outer,decl,use = enc[e]
    if place=='in':
        return f"{o}template <class T, class Q, {P}> struct W {{}};\ntemplate <class T, {PART}> struct W<T, int, {A}> {{ static constexpr int v = 1; }};\n{c}static_assert({use}W<n::S, int, {U}>::v == 1);\n"
    return (f"{o}template <class T, class Q, {P}> struct W;\n{c}{outer}template <class T, class Q, {P}> struct {decl}W {{}};\n"
            f"{outer}template <class T, {PART}> struct {decl}W<T, int, {A}> {{ static constexpr int v = 1; }};\nstatic_assert({use}W<n::S, int, {U}>::v == 1);\n")
for name,(e,pl) in {'NtInTmpl':('NtInTmpl','in'),'MemberClass':('Template','in'),'ExplicitSpecHost':('Explicit','in'),'NonTemplateHost':('Ordinary','in'),'NestedPartialClassOut':('Partial','out'),'OutOfClass':('Template','out')}.items():
    open(name+'.cpp','w').write(pre+src(e,pl))
