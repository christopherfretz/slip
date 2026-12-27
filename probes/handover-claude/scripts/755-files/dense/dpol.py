import dense
P={}
for h,fs in(('==','operator=='),('<<','operator<<'),('swap','swap'),('to_string','to_string'),('begin/end','begin end')):
    for w in('',', in a template'):
        for s in('R','R B','R B '+fs): P[f'{h} base{w} STAY {s}']=dict(dense.P[f'{h} base{w}'],policy=s.split())
P['== none, conversion STAY R']=dict(dense.P['== none, conversion'],policy=['R'])
P['swap none, using std::swap STAY R']=dict(dense.P['swap none, using std::swap'],policy=['R'])
P['swap none, inside std::reverse STAY R']=dict(dense.P['swap none, inside std::reverse'],policy=['R'])
for w in('',', in a template'):
    for s in('R B Out','R B operator<< Out','R B f','R B operator== f'): P[f'{"==" if "==" in s or s=="R B f" else "<<"} base{w} STAY {s}']=dict(dense.P[f'{"==" if "==" in s or s=="R B f" else "<<"} base{w}'],policy=s.split())
