"""Entry H (= hit(t)) written after the point where the check's result is decided. Start-up observer and friend-constant observer."""
D='''int fx();
int fv(...);
struct Any { template <class... X> Any(X &&...); int operator+(int); };
template <class T> concept Is77 = sizeof(T) == 77;
template <class T, class U> concept Two77 = sizeof(T) == 77;
template <class T> struct Ty { };
template <class... T> struct Tys { };
template <int... I> struct In { };
template <class T> concept Eq = requires (T t) { t == t; };
'''
OBS={'start':('''inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
''','int *b = &St<long>::v;\nint *a = &St<int>::v;\nint main() { return n; }\n'),
'friend':('''struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
''','int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];\nint z = sizeof(K<int>);\nint main() { return sizeof(seen) / sizeof(int); }\n')}
STOP={'op':'t == t;','call':'nope(t);','type':'typename T::nope;','static':'T::nope;','member':'t.nope;','nested':'requires (sizeof(T) == 77);','nested-concept':'requires Eq<T>;','ret':'{ t.v } -> Is77;','noexcept':'{ fx() } noexcept;','addr':'&T::nope;'}
LATER={'simple':'hit(t);','compound':'{ hit(t) } -> Is77;','cnoexcept':'{ hit(t) } noexcept;','type':'typename Ty<decltype(hit(t))>;','nested':'requires (sizeof(hit(t)) == 4);','inner':'requires requires { hit(t); };'}
C={}
for a,s in STOP.items():
    for b,l in LATER.items(): C[f'later/{a}/{b}']='requires (T t) { %s %s }'%(s,l)
F='T::nope'; H='hit(t)'
REST={'plus':f'{F} + {H};','plus-op':f'(t == t) + {H};','plus-call':f'nope(t) + {H};','eq':f'{F} == {H};','comma':f'{F}, {H};','cond':f'{F} ? {H} : 0;','cond-else':f'true ? {F} : {H};','andand':f'{F} && {H};','oror':f'{F} || {H};','assign':f'{F} = {H};','subscript':f'{F}[{H}];','subscript-member':f't.nope[{H}];',
'arg2':f'fv({F}, {H});','arg2-op':f'fv(t == t, {H});','arg2-call':f'fv(nope(t), {H});','arg2-type':f'fv(sizeof(typename T::nope), {H});','callee-static':f'{F}({H});','callee-member':f't.nope({H});','callee-tmpl':f'fv<typename T::nope>({H});','adl-arg2':f'nope({F}, {H});','ctor-arg2':f'Any({F}, {H});','brace2':f'Any{{{F}, {H}}};','ilist':f'new int[2]{{{F}, {H}}};','new-type':f'new (typename T::nope)({H});','new-place':f'new ({F}) int({H});','cast':f'static_cast<typename T::nope>({H});','fcast':f'typename T::nope({H});','ccast':f'(typename T::nope)({H});',
'targ2':f'typename Tys<typename T::nope, decltype({H})>;','targ2-expr':f'typename Tys<decltype({F}), decltype({H})>;','ntarg2':f'typename In<{F}, sizeof({H})>;','decltype-comma':f'typename Ty<decltype({F}, {H})>;','ret-after':f'{{ {F} }} -> Two77<decltype({H})>;','ret-after-op':f'{{ t == t }} -> Two77<decltype({H})>;','ret-other':f'{{ t.v }} -> Two77<decltype({H})>;','noexcept-ret':f'{{ fx() }} noexcept -> Two77<decltype({H})>;','nested-and':f'requires ({F} && sizeof({H}));','nested-conj':f'requires Is77<T> && requires {{ {H}; }};','nested-conj-paren':f'requires (sizeof(T) == 77 && sizeof({H}) == 4);','addr-arg':f'fv(&{F}, {H});','lambda':f'[](auto x) {{ return {F} + hit(x); }}(t);','sizeof-plus':f'sizeof({F}) + sizeof({H});','alignof-plus':f'alignof(typename T::nope) + sizeof({H});','memptr':f'(t.*{F})({H});','arrow':f'(&t)->nope({H});','opcall':f'{F}(1)({H});','three':f'{F} + {F} + {H};','neg':f'-{F} - {H};','throw':f'{F} ? throw {H} : 0;'}
for a,s in REST.items(): C['rest/'+a]='requires (T t) { %s }'%s
C|={'param/type':'requires (T t, typename T::nope u, decltype(hit(t)) v) { true; }','param/body':'requires (T t, typename T::nope u) { hit(t); }',
'disj/later-in-first':'requires (T t) { t == t; hit(t); } || Is77<T>','disj/later-in-second':'Is77<T> || requires (T t) { t == t; hit(t); }','disj/both':'requires (T t) { t == t; hit(t); } || requires (T t) { t == t; hit(t); }','disj/rest-in-second':'Is77<T> || requires (T t) { T::nope + hit(t); }',
'conj/second':'Is77<T> && requires (T t) { hit(t); }','conj/not':'!requires (T t) { t == t; hit(t); } && Is77<T>','atomic/paren-and':'(bool)(sizeof(T) == 77 && requires (T t) { hit(t); })','atomic/not':'(!requires (T t) { t == t; hit(t); } && sizeof(T) == 77)','atomic/plus':'(T::nope + sizeof(hit(T{})) == 77)','atomic/and':'(T::nope && sizeof(hit(T{})) == 77)','atomic/two-requires':'(bool)(requires (T t) { t == t; } && requires (T t) { hit(t); })',
'control/first':'requires (T t) { hit(t); t == t; }','control/left':'requires (T t) { hit(t) + T::nope; }'}
P={}
for o,(d,e) in OBS.items():
    for n,c in C.items():
        P[f'{o}/{n}']=(d+'namespace acme { int hit(const K<int> &); }\n'+D+f'template <class T> concept C = {c};\n','namespace legacy { struct E { int v; }; }\nstatic_assert(!C<legacy::E>);\n'+e)
