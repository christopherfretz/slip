"""WP-619's wrong programs, published? twins2/noacc of 619-files/twins: legacy -> acme, dep read-only. Both modes."""
import sys; sys.path.insert(0,'$BUILD/617-scratch/tw619')
import twins2,noacc
P={}
def add(n,q):
    dep,pre=q[:2]
    for s in('20','23'): P[f'{n}-{s}']={'f':{'m.cpp':'#include "d.h"\n'+pre.replace('legacy','@N@')},'ro':{'d.h':dep},'std':{'m.cpp':'c++'+s},'from':'legacy','to':'acme'}
for n in('adl_ctl','adl_conv_init','own_conv_init','adl_conv_bcp_t','own_conv_bcp_t'): add(n,twins2.P[n])
for n in('auto_call_inj_conv','member_call_inj_conv','eq_call_inj_conv'): add(n,noacc.P[n])
