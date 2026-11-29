# WP-178 FR1 re-review: updated and added naive edits (merged into zz_wrong.W)
def extra(R, REN):
    return {
 'friend-first-declaration-refused': [
   ('plain move, friend unqualified', 'pre', [REN('box.h'), R('obs1.cpp','legacy::Box','acme::Box'), R('obs2.cpp','Box::secret','acme::Box::secret')]),
   ('plain move, friend qualified legacy::probe', 'pre', [REN('box.h'), R('obs1.cpp','legacy::Box','acme::Box'), R('obs2.cpp','Box::secret','acme::Box::secret'), R('box.h','friend constexpr int probe(int);','friend constexpr int legacy::probe(int);')])],
 'operator-s4-stays-kept': [('S4 not applied: operator+ moves with caller', 'pre', [REN(), R('a.cpp','  Dep a{2};\n  Dep b{3};','  legacy::Dep a{2};\n  legacy::Dep b{3};'), R('a.cpp','operator+(Dep a, Dep b)','operator+(legacy::Dep a, legacy::Dep b)'), R('a.cpp','legacy::caller()','acme::caller()')])],
 'using-decl-split': [('respell alone', 'post', [R('a.cpp','using legacy::f;\n  using acme::f;','using acme::f;')]), ('keep', 'post', [R('a.cpp','using legacy::f;\n  using acme::f;','using legacy::f;')])],
 's4-pointer-parameter': [
   ('S4 not applied, call respelled', 'pre', [REN(), R('a.cpp','(const Dep *d)','(const legacy::Dep *d)'), R('a.cpp','legacy::other()','acme::other()'), R('a.cpp','legacy::hash_value(&d)','acme::hash_value(&d)')]),
   ('S4 not applied, call left legacy::', 'pre', [REN(), R('a.cpp','(const Dep *d)','(const legacy::Dep *d)'), R('a.cpp','legacy::other()','acme::other()')])],
 's4-template-argument': [
   ('S4 not applied, call respelled', 'pre', [REN(), R('a.cpp','other::Box<Dep>','other::Box<legacy::Dep>'), R('a.cpp','legacy::other_fn()','acme::other_fn()'), R('a.cpp','legacy::hash_value(b)','acme::hash_value(b)')]),
   ('S4 not applied, call left legacy::', 'pre', [REN(), R('a.cpp','other::Box<Dep>','other::Box<legacy::Dep>'), R('a.cpp','legacy::other_fn()','acme::other_fn()')])],
 's4-dependency-template': [
   ('S4 not applied, call respelled', 'pre', [REN(), R('a.cpp','const DepBox<sub::Mine>','const legacy::DepBox<sub::Mine>'), R('a.cpp','legacy::DepBox<legacy::sub::Mine>','legacy::DepBox<acme::sub::Mine>'), R('a.cpp','legacy::hash_value(b)','acme::hash_value(b)')]),
   ('S4 not applied, call left legacy::', 'pre', [REN(), R('a.cpp','const DepBox<sub::Mine>','const legacy::DepBox<sub::Mine>'), R('a.cpp','legacy::DepBox<legacy::sub::Mine>','legacy::DepBox<acme::sub::Mine>')])],
 'hazard-06-dep-template-customisation-point-uninstantiated': [
   ('S4 not applied, call respelled', 'pre', [REN(), R('a.cpp','hash_value(const Dep &d)','hash_value(const legacy::Dep &d)'), R('a.cpp','legacy::hash_value(legacy::Dep{5})','acme::hash_value(legacy::Dep{5})'), R('a.cpp','legacy::mover()','acme::mover()')]),
   ('S4 not applied, call left legacy::', 'pre', [REN(), R('a.cpp','hash_value(const Dep &d)','hash_value(const legacy::Dep &d)'), R('a.cpp','legacy::mover()','acme::mover()')])],
 'operator-r6c-coroutine': [('S4 not applied: operator co_await moves', 'pre', [REN(), R('a.cpp','operator co_await(DepAwaitable)','operator co_await(legacy::DepAwaitable)'), R('a.cpp','run(DepAwaitable d)','run(legacy::DepAwaitable d)'), R('a.cpp','inline legacy::Task driver() { return legacy::run(','inline acme::Task driver() { return acme::run('), R('a.cpp','inline legacy::Task stays','inline acme::Task stays')])],
 'operator-r6c-defaulted-comparison': [('S4 not applied: operator== moves', 'pre', [REN(), R('a.cpp','operator==(Dep a, Dep b)','operator==(legacy::Dep a, legacy::Dep b)'), R('a.cpp','  Dep d;','  legacy::Dep d;'), R('a.cpp','legacy::Wrap{{3}} == legacy::Wrap{{3}}','acme::Wrap{{3}} == acme::Wrap{{3}}')])],
 'binding-get-kept': [('S4 not applied: get moves', 'pre', [REN(), R('a.cpp','get(const DepPair &p)','get(const legacy::DepPair &p)'), R('a.cpp','  DepPair p{2, 3};','  legacy::DepPair p{2, 3};'), R('a.cpp','legacy::sum()','acme::sum()')])],
 'two-view': [
   ('respell legacy::sub::Dep to acme::sub::Dep', 'post', [R('a.cpp','legacy::sub::Dep{1}','acme::sub::Dep{1}')]),
   ('Dep left unqualified in moved Mine', 'post', [R('mine.h','  legacy::sub::Dep d;','  Dep d;')]),
   ('dep_val(d.v) left unqualified in moved combine', 'post', [R('mine.h','return legacy::sub::dep_val(d.v)','return dep_val(d.v)')]),
   ('b.cpp dep_val respelled acme::sub::dep_val', 'post', [R('b.cpp','legacy::sub::dep_val(d.v)','acme::sub::dep_val(d.v)')]),
   ('const Dep& left unqualified in combine', 'post', [R('mine.h','combine(const legacy::sub::Dep &d','combine(const Dep &d')])],
 'using-decl-u2-same-side-kept': [
   ('over-qualify ext::helper()', 'post', [R('a.cpp','return helper();','return ext::helper();')]),
   ('using-declaration left in legacy', 'post', [R('a.cpp','namespace acme {\nusing ext::helper;\n','namespace legacy {\nusing ext::helper;\n} namespace acme {\n')]),
   ('using-declaration respelled acme::helper', 'post', [R('a.cpp','using ext::helper;','using acme::helper;')])],
 'dependency-keeps-old-root': [
   ('Status left unqualified in moved Service', 'post', [R('app.h','  legacy::Status last;','  Status last;')]),
   ('ok(2) left unqualified', 'post', [R('a.cpp','legacy::ok(2)','ok(2)')])],
 'new-root-already-used': [
   ('moved(): helper() not ::-qualified', 'post', [R('a.cpp','return ::helper() + 2','return helper() + 2')]),
   ('resident(): shared_val() not ::-qualified', 'post', [R('a.cpp','return ::shared_val()','return shared_val()')]),
   ('clash moves (S5 off)', 'post', [R('a.cpp','constexpr int clash(int x) { return x + 1; }\n} namespace acme {\n','} namespace acme {\nconstexpr int clash(int x) { return x + 1; }\n'), R('a.cpp','legacy::clash(1) == 2','acme::clash(1) == 2')])],
 'using-decl-u2-other-side': [('helper() left unqualified', 'post', [R('a.cpp','return ext::helper();','return helper();')])],
 'alias-u3-none-reached-stayer-view': [('retarget L', 'post', [R('a.cpp','L = legacy::sub','L = acme::sub')])],
 'requalify-r12-macro-no-edit': [('edit the body (#define NS acme::)', 'post', [R('a.cpp','#define NS legacy::','#define NS acme::')])],
 'operator-r6c-conversion-kept': [('omit legacy:: in Mine(Dep)', 'post', [R('a.cpp','Mine(legacy::Dep d)','Mine(Dep d)')])],
 'macro-pasted-refused': [('plain move', 'pre', [REN(), R('a.cpp','legacy::g()','acme::g()')])],
 'operator-r6b-u6-unknown-refused': [('plain move', 'pre', [REN(), R('a.cpp','other::Deep<66, legacy::Tag>','other::Deep<66, acme::Tag>')])],
 'operator-r6b-unknown-ordinary-refused': [('operator<< moves, caller stays (M4 wrap)', 'pre', [R('a.cpp','namespace legacy {\nconstexpr int operator<<','namespace acme {\nconstexpr int operator<<'), R('a.cpp','constexpr int caller()','} namespace legacy {\nconstexpr int caller()')])],
 'requalify-r12-crossing-readonly-refused': [('plain move', 'pre', [REN()])],
 'operator-r6c-new-delete': [],
    }
