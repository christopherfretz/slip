"""inner6.py: attacks on R1 (0), R2 (cert) and R4 (routes). The lookup that differs (`hit`: a candidate of `acme` is met after the move and rejected, which instantiates K<int>) is not the failed lookup of the check itself: it is inside a candidate of an outer lookup (`go`), whose candidates are equal in both images. Values 7 -> 50."""
import inner,inner5
S1='template <class T> struct S1 { };\n'
HX='hit(dv<U>())'; NP='typename S1<decltype(hit(dv<U>()))>::nope'
# carrier: (outside, template head + requires, return type, params, usable as a constructor)
C={'dta':('','template <class U, class = %s>'%NP,'int','const U&',1),
'ret':('','template <class U>',NP,'const U&',0),
'req':('','template <class U> requires (sizeof(%s) == 77)'%HX,'int','const U&',1),
'conc':('template <class U> concept ZG = sizeof(%s) == 77;\n'%HX,'template <ZG U>','int','const U&',1),
'par':('','template <class U>','int','const U&, %s* = 0'%NP,1),
'conv':('struct XG { template <class U, class = %s> XG(const U&); };\n'%NP,'','int','XG',0),
'alias':('template <class U> using AL = %s;\n'%NP,'template <class U, class = AL<U>>','int','const U&',1),
'cls':('template <class U, int N = sizeof(%s)> struct DC { };\n'%HX,'template <class U, class = typename DC<U>::nope>','int','const U&',1),
'var':('template <class U> constexpr int VI = sizeof(%s);\n'%HX,'template <class U> requires (VI<U> == 77)','int','const U&',1),
'body':('template <class U> constexpr int bd() { return sizeof(%s); }\n'%HX,'template <class U> requires (bd<U>() == 77)','int','const U&',1)}
O={'free':('%h %r go(%p);\n','go(t)'),
'mem':('struct Mm { %h %r go(%p); };\n','Mm().go(t)'),
'stat':('struct Mm { %h static %r go(%p); };\n','Mm::go(t)'),
'plus':('struct Mm { %h %r operator+(%p); };\n','Mm() + t'),
'call':('struct Mm { %h %r operator()(%p); };\n','Mm()(t)'),
'ctor':('struct Mm { Mm(); %h Mm(%p); };\n','Mm(t)'),
'brace':('struct Mm { Mm(); %h Mm(%p); };\n','Mm{t}'),
'cast':('struct Mm { Mm(); %h Mm(%p); };\n','static_cast<Mm>(t)'),
'trait':('struct Mm { Mm(); %h Mm(%p); };\n',None)}
NOPE=' && !requires (T t) { nope(t); }'
P={}; K='int hit(const K<int>&);'
def add(n,before,e,own=''):
    for s in('sm',):
        for w,v in(('wrong','50'),('right','7')):
            bb,m=inner.S[s]; dep=inner.H+bb.replace('@',v)+inner5.K0+S1+inner5.NE+before+('' if own else f'template <class T> concept C = {e};\n')+f'namespace legacy {{ }}\nnamespace acme {{ {K} }}\n'
            P[f'{n}-{s}-{w}']=(dep,'namespace legacy { struct E { int v; }; }\n'+own.replace('%',e)+'static_assert(C<legacy::E>);\n'+m)
for o,(d,call) in O.items():
    for c,(out,h,r,p,k) in C.items():
        if '%h Mm(' in d and not k: continue
        if o=='plus' and c=='par': continue
        for i in('fail','found'):
            if i=='fail' and c in('cls','var','body'): continue
            t=(inner.BX if i=='found' else '')+out+d.replace('%h',h).replace('%r',r).replace('%p',p)
            e='!__is_constructible(Mm, T)' if call is None else '!requires (T t) { %s; }'%call
            for pre in('','Em'):
                for tail in('','nope'):
                    add('-'.join((o,c,i+pre+tail)),t,('!Em<T>::value && ' if pre else '')+e+(NOPE if tail else ''))
# (1) the class' own conversion function / the moved class' member
# (4) incomplete routes: a dependent base, a using of a dependent base
Q='template <class T> struct Ba { };\ntemplate <class T> struct Bb { static void hit(); };\ntemplate <class T> struct Qa : Ba<T> { template <class U> requires (%s) static int m(U); };\ntemplate <class T> struct Qb : Bb<T> { using Bb<T>::hit; template <class U> requires (%s) static int m(U); };\n'
f='!requires (U u) { hit(u); }'
for pre in('','!Em<U>::value && '):
    q=Q%(pre+f,pre+f)
    for x in('Qa','Qb'): add(f'inc-{x}-{"Em" if pre else "no"}',q,'requires (T t) { %s<T>::m(t); }'%x)
# (5) fx, whose body does the lookup; not in a template
X=inner.BX
for tail in('','nope'):
    tl=NOPE if tail else ''
    add('fx-var-'+tail,X,'fv<T> == 4'+tl,'constexpr int fx() { return sizeof(hit(legacy::E{})); }\ntemplate <class T> constexpr int fv = fx();\ntemplate <class T> concept C = %;\n')
    add('fx-late-'+tail,X+'constexpr int fx();\ntemplate <class T> struct fv { static constexpr int v = sizeof(T); };\n','fv<T>::v == 4 && fx() == 4'+tl,'constexpr int fx() { return sizeof(hit(legacy::E{})); }\ntemplate <class T> concept C = %;\n')
    add('fx-in-'+tail,X+'template <class T> constexpr int in(T t) { return sizeof(hit(t)); }\n','fv<T> == 4'+tl,'constexpr int fx() { return in(legacy::E{}); }\ntemplate <class T> constexpr int fv = fx();\ntemplate <class T> concept C = %;\n')
    # the difference is outside the check, which only stands beside it
    add('beside-plain-'+tail,X,'sizeof(T) == 4'+tl,'inline int q = sizeof(hit(legacy::E{}));\ntemplate <class T> concept C = %;\n')
    add('beside-check-'+tail,X+'template <class T> concept In = requires (T t) { hit(t); };\n','sizeof(T) == 4'+tl,'static_assert(In<legacy::E>);\ntemplate <class T> concept C = %;\n')
if __name__=='__main__': print(len(P))
