from t_j import *
al=dict(modes=('engine','ladders'),show=('c++20',))
run('Jenum-k',P['enum'],DN,policy='stay legacy::name\nstay legacy::Kind\n',**al)
run('Jspec-i',P['spec'],DN,policy='stay legacy::Info\n',**al)
