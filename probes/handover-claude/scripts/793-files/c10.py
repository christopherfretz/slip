exec(open('$BUILD/793-scratch/c9.py').read())
S={}
T='namespace third {\n'+CAST+'}\n'
tw('q_chain','namespace third {\n'+CAST+'}\n'+ns('acme','using third::isa;\n'),U,None)      # dependency re-exports third's; own names acme's
tw('q_direct','namespace third {\n'+CAST+'}\n'+ns('acme','struct Z {};\n'),'using third::isa;\n',None) # third namespace
tw('q_dirv','namespace third {\n'+CAST+'}\n'+ns('acme','using namespace third;\n'),U,None)  # only through a using-directive
tw('q_dirv3','namespace third {\n'+CAST+'}\n'+ns('acme','using namespace third;\n'),'using third::isa;\n',None)
