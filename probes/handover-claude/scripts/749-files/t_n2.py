# t_n2.py: Nb with holds by hand: a = the aliases, b = aliases + the classes they name, c = the classes alone, d = aliases + the two classes that a use needs
from run import *
import t_n
al=''.join(f'stay legacy::Temp{c}\n' for c in ('Node','Leaf','Text')); cl=''.join(f'stay legacy::{c}\n' for c in ('Node','Leaf','Text'))
def go(n,src):
    for k,p in (('a',al),('b',al+cl),('c',cl)): run(n+'-'+k,src,t_n.DEP,policy=p,modes=('engine','ladders'),show=('c++20',))
t_n.go=go; exec(compile(open('$BUILD/749-scratch/t_n.py').read().split("if __name__=='__main__':")[1].replace('\n    ','\n').lstrip(),'x','exec'),{**t_n.__dict__,'go':go})
