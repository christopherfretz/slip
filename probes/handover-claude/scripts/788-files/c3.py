exec(open('$BUILD/788-scratch/progs.py').read())
K={}
K['plain_named']=P('#define CASE(N, V) case tok::N##kw_: return V;\n',['CASE(x, 9)'],h=HN.replace('kw_alpha','xkw_')+RES)
K['readers_named']={**S['readers_split'],'own/b.cpp':S['readers_split']['own/b.cpp'].replace('CASE(, 9)','CASE(alpha, 9)').replace('g(2)','g(1)')}
K['empty_only_named']=S['named_only']
K['tw_two_readers_named']={k:v.replace('CASE(, 9)','CASE(unk, 9)').replace('CASE(, 4)','CASE(alpha, 4)').replace('unknown','kw_unk') for k,v in S['tw_two_readers'].items()}
S=K
