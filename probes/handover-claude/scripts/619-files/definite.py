"""definite.py: the programs of the set `fail` whose check is SATISFIED in both images: no failed lookup, the rule plays no part."""
import na
P={}
for e in('ctl','start_used','start_bound','start_vartempl','start_ctorattr'):
    dep,obs=na.E[e]
    a=na.DEP+dep+na.BASE.replace('constexpr int hit(const B&) { return 1; }','struct R { int nope; }; constexpr R hit(const B&) { return {1}; }')+'template <class T> concept C = requires (T t) { hit(t).nope; };\nnamespace legacy { }\nnamespace acme { %s }\n'%na.CAND['conv'].replace('constexpr int hit','constexpr R hit').replace('return 1','return {1}')
    P['sat-'+e]=(a,'namespace legacy { struct E : B { int v; }; }\nstatic_assert(C<legacy::E>);\n'+obs)
