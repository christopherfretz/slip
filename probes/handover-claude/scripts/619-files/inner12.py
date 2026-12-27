S=open('$BUILD/619-scratch/probe2/before.cpp').read(); i=S.index('namespace legacy')
D,M=S[:i],S[i:]; L=M.replace('int (*const pf)() = __builtin_constant_p(flag(Tag{})) ? fifty : seven;','auto pf = [x = __builtin_constant_p(flag(Tag{}))] { return x ? 50 : 7; };')
P={'min':(D,M),'lam':(D,L),'min-right':(D.replace('return 50','return 7'),M),'lam-right':(D,L.replace('50 :','7 :'))}
