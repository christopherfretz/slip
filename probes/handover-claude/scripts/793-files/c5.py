exec(open('$BUILD/793-scratch/c2.py').read())
KEEP=dict(S)
S={}
OTH=ns('other',CAST); BAD=ns('third','template <class To, class From> requires (sizeof(From) > 1) bool isa(const From &f) { return false; }\n')
UO='using other::isa;\n'
# the dependency writes a using-declaration in the new namespace
one('u_same',h(OTH,ns('acme',UO)),ns('legacy',UO+TOK+GO))                       # same entity: right
one('u_same_p',h(OTH,ns('acme',UO+'struct Opt { int d; };\n')),ns('legacy',UO+TOK+GO),MAIN2,own_c_cpp=OPT)
one('u_diff',h(OTH,BAD,ns('acme','using third::isa;\n')),ns('legacy',UO+TOK+GO))  # another set: wrong if joined
one('u_diff_p',h(OTH,BAD,ns('acme','using third::isa;\nstruct Opt { int d; };\n')),ns('legacy',UO+TOK+GO),MAIN2,own_c_cpp=OPT)
one('u_mix',h(OTH,BAD,ns('acme','struct Opt { int d; };\n')),ns('legacy',UO+'template <class To> int isa(int f) { return f; }\n'+TOK+GO),MAIN2,own_c_cpp=OPT) # own overload beside it
one('u_dir',h(OTH,ns('acme','struct Opt { int d; };\n')),ns('legacy','using namespace other;\n'+TOK+GO),MAIN2,own_c_cpp=OPT) # by directive, control
one('u_twouse',h(OTH,ns('acme','struct Opt { int d; };\n')),ns('legacy',UO+UO+TOK+GO),MAIN2,own_c_cpp=OPT)
