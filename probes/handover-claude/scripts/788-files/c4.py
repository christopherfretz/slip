exec(open('$BUILD/788-scratch/progs.py').read())
K={}
HB=HN.replace('kw_alpha,','kw_alpha, kw_beta,')+RES
# two names of one argument: both end at the parameter
K['one_arg_two_names']=P('#define CASE(N, V) case tok::N: return V;\n',['CASE(kw_alpha + 0 * legacy::tok::kw_beta, 3)'],h=HB)
# the group is an operand and holds the head: kw_ ## N joins the last token of the group
K['head_in_group']=P('#define CASE(N, ...) case __VA_OPT__(tok::kw_) ## N: return 3 __VA_OPT__(+) __VA_ARGS__;\n',['CASE(alpha, 1)'],h=HB)
# a ## __VA_OPT__(b ... c) ## d : two names, one chain
K['group_two_names']=P('#define CASE(N, V, ...) case tok::kw_ ## __VA_OPT__(alpha + 0 * tok::kw_) ## N: return V;\n',['CASE(beta, 3, 1)'],h=HB)
K['group_mixed']=P('#define CASE(N, V, ...) case tok::kw_ ## __VA_OPT__(alpha + 0 * tok::kw_) ## N: return V;\n',['CASE(beta, 3, 1)','CASE(beta, 9)'],h=HB)
K['group_end']=P('#define CASE(V, ...) case tok::kw_ ## __VA_OPT__(alpha): return V;\n',['CASE(3, 1)','CASE(9)'],h=HB)
K['group_end_named']=P('#define CASE(V, ...) case tok::kw_ ## __VA_OPT__(alpha): return V;\n',['CASE(3, 1)'],h=HB)
K['va_opt_comma_chain']=P('#define CASE(V, N, ...) case tok::kw_ ## N __VA_OPT__(+) ## __VA_ARGS__: return V;\n',['CASE(3, alpha)'],h=HB)
S=K
