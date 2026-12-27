"""the 16 wrong programs of the attack set that main accepts by outcome"""
import inner6
N=['ctor-var-found-sm-wrong', 'ctor-var-foundEm-sm-wrong', 'ctor-body-found-sm-wrong', 'ctor-body-foundEm-sm-wrong', 'brace-var-found-sm-wrong', 'brace-var-foundEm-sm-wrong', 'brace-body-found-sm-wrong', 'brace-body-foundEm-sm-wrong', 'cast-var-found-sm-wrong', 'cast-var-foundEm-sm-wrong', 'cast-body-found-sm-wrong', 'cast-body-foundEm-sm-wrong', 'trait-var-found-sm-wrong', 'trait-var-foundEm-sm-wrong', 'trait-body-found-sm-wrong', 'trait-body-foundEm-sm-wrong']
P={n:inner6.P[n] for n in N}
P.update({n.replace("-wrong","-right"):inner6.P[n.replace("-wrong","-right")] for n in N if n.replace("-wrong","-right") in inner6.P})
