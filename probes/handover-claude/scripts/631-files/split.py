P={}
D='namespace acme{ static_assert(sizeof(char)==1); }\n'
pre='namespace legacy{ struct M{int v;}; static_assert(sizeof(M)==4); struct S{int v;}; static_assert(sizeof(S)==4,"s"); }\nint main(){ legacy::M m{7}; legacy::S s{0}; return m.v+s.v; }'
P['whole']=(D,pre)
def part(sm): return ('namespace acme{ struct M{int v;}; %s}\nnamespace legacy{ %sstruct S{int v;}; static_assert(sizeof(S)==4,"s"); }\nint main(){ acme::M m{7}; legacy::S s{0}; return m.v+s.v; }'%(('static_assert(sizeof(M)==4); ','') if sm else ('','static_assert(sizeof(acme::M)==4); ')))
P['part_sa_moves']=(D,pre,part(1),'')
P['part_sa_stays']=(D,pre,part(0),'')
