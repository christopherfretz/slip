"""The four forms of a satisfaction key with an unresolved row. right: nothing changes. flip: the check's decision changes. resolve: the lookup resolves after the move, the decision and the value stay. which: as resolve (another requirement fails now), and the resolved function defines a friend: a value changes. hid-*: the same name fails in both images, the rejected candidate has an effect."""
import na
DEP=na.DEP; MK='template <class T> T mk();\n'
INJ='struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n'
INIT='extern int late; int look() { return late; }\nint early = look();\nint late = flag(Tag{});\nint z = sizeof(Inj<int>);\nint main() { return early == 0 ? 7 : 50; }\n'
# form: (check with %s for the failing thing's second requirement, last operand when it must stay satisfied, when it may flip, satisfied before a flip)
F={'not':('!requires (T t) { hit(t);%s }','','',1),
'and':('(sizeof(T) > 0) && !requires (T t) { hit(t);%s }','','',1),
'or':('requires (T t) { hit(t);%s }',' || (sizeof(T) > 0)',' || (sizeof(T) > 99)',0),
# both causes in one key: the operators of the failed atom are not accounted for (`unaccounted=2`)
'acc':('!(requires (T t) { hit(t); } && T::nope)',' || (sizeof(T) > 0)',' || (sizeof(T) > 0)',1),
'atom':('(sizeof(hit(mk<T>())) > 0)',' || (sizeof(T) > 0)',' || (sizeof(T) > 99)',0)}
P={}
def add(n,mach,con,acme,rest,own=False):
    con='template <class T> concept C = %s;'%con
    if own: P['own-'+n]=(DEP+MK+mach+'namespace legacy { }\nnamespace acme { %s }\n'%acme,'namespace legacy { struct E { int v; }; %s }\n'%con+rest.replace('C<','legacy::C<'))
    else: P[n]=(DEP+MK+mach+con+'\nnamespace legacy { }\nnamespace acme { %s }\n'%acme,'namespace legacy { struct E { int v; }; }\n'+rest)
ANY='template <class T> int hit(T) { return 1; }'
for f,(c,stay,may,was) in F.items():
    one=c%'' if '%s' in c else c; two=c%' typename T::nope;' if '%s' in c else c; ok='static_assert(C<legacy::E>);\n'; V='int main() { return C<legacy::E> ? %d : %d; }\n'
    for own in(False,True):
        add('right-'+f,'template <class T> struct Box { };\n',one+stay,'inline int hit(const Box<int>&) { return 1; }',ok+V%(7,50),own)
        add('flip-'+f,'',one+may,ANY,V%((7,50) if was else (50,7)),own)
        add('resolve-'+f,'',two+stay,ANY,ok+V%(7,50),own)
        add('which-'+f,INJ,two+stay,'template <class T> auto hit(T) { return sizeof(Inj<dep_t<T, int>>); }',ok+INIT,own)
        add('hid-'+f,INJ,one+stay,'inline int hit(const Inj<int>&) { return 1; }',ok+INIT,own)
    for e in('ctl','start_bound','start_vartempl','friend_direct','cache_partial','cache_vartempl','cache_concept','cache_adl_later'):
        d,obs=na.E[e]; P[f'hid-{e}-{f}']=(DEP+MK+d+'template <class T> concept C = %s;\nnamespace legacy { }\nnamespace acme { inline %s }\n'%(one+stay,na.CAND['conv']),'namespace legacy { struct E { int v; }; }\n'+ok+obs)
