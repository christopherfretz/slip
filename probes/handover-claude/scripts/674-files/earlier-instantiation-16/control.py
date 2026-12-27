import pathlib
S=(pathlib.Path(__file__).parent.parent/'rejected-candidate/before.cpp').read_text(); i=S.index('namespace legacy')
P={'min':(S[:i],S[i:]),'noz':(S[:i],S[i:].replace('int z = sizeof(K<int>);\n',''))}
P['fallbackless']=(S[:i].replace('int touch(...);','int touch(...);').replace('int touch(const','int other(const'),S[i:])
