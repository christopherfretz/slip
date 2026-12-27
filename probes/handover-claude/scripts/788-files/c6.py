S={}
RO='''#pragma once
namespace acme {
namespace detail { struct Base { int b = 3; }; }
template <class B, class T> class Trailing : public detail::Base { protected: int get() const { return static_cast<const B *>(this)->n + b; } };
struct Resident { int r; }; inline int stayer() { return 2; }
}
'''
def P(friend,h=''):
    return {'dep/d.h':RO,'own/a.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy {\ninline int stayer() { return 1; }\nstruct Token { int t; };\nclass Args final : private acme::Trailing<Args, Token> {\n  '+friend+'\n  int n;\npublic:\n  explicit Args(int k) : n(k) {}\n  int all() const { return get(); }\n};\n}\n',
    'own/a.cpp':'#include "own/a.h"\nusing namespace legacy;\nint main() { return Args(4).all(); }\n'}
S['friend_injected']=P('friend Trailing;')
S['friend_full']=P('friend class acme::Trailing<Args, Token>;')
S['friend_typename']=P('friend acme::Trailing<Args, Token>;')
for n in ('friend_injected','friend_full','friend_typename'):
    q=dict(S[n]); q['own/a.h']=q['own/a.h'].replace('  int all() const','  int away() const;\n  int use() const { return away(); }\n  int all() const'); S['stays_'+n]=q
