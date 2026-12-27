import re,rsec
H=rsec.H; Pre=rsec.Pre
def keep(ss): return (re.sub(r'^#ifdef (__cpp_lib_ranges_\w+)',lambda m:m[0] if m[1][17:] in ss else '#if 0',H,flags=re.M),Pre)
P={'chunk_stride':keep({'chunk','stride'}),'slide_cartesian':keep({'zip','cartesian_product'}),'enumerate':keep({'enumerate'}),'as_const':keep({'as_const'})}
P={n:q for n,q in P.items()}
