| `adl-both-kept-by-context` | qualify legacy::fn | caught (compile): no member named 'fn' in namespace 'legacy'; did you mean simply 'fn'? |
| `adl-callee-moves-arg-stays-qualified` | fn(d) left unqualified | caught (compile): use of undeclared identifier 'fn'; did you mean 'acme::fn'? |
| `adl-greedy-elsewhere-qualified` | process(d) left unqualified | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `adl-greedy-in-home-refused` | plain move | caught (compile): static assertion failed due to requirement 'call() == 1' |
| `adl-greedy-in-home-refused` | qualify acme::process(v) | caught (compile): static assertion failed due to requirement 'call() == 1' |
| `adl-hidden-friend-greedy-kept` | qualify acme::to_string | caught (compile): static assertion failed due to requirement 'acme::to_string(acme::Mine{}) == 1' |
| `adl-hidden-friend-refused` | move g with the block | caught (compile): static assertion failed due to requirement 'acme::sub::g() == 4' |
| `adl-home-is-associated-kept` | qualify legacy::hook | caught (compile): use of undeclared identifier 'legacy' |
| `adl-suppressed-by-object` | tag(d) left unqualified | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `alias-in-moved-block-respelled-from-root` | alias kept as bytes | caught (compile): static assertion failed due to requirement 'acme::g() == 11' |
| `alias-kept` | retarget | caught (compile): no namespace named 'sub' in namespace 'acme'; did you mean 'legacy::sub'? |
| `alias-mixed-uses-respelled` | retarget | caught (compile): no member named 'Dep' in namespace 'acme::sub'; did you mean 'legacy::sub::Dep'? |
| `alias-mixed-uses-respelled` | keep L::Mine | caught (compile): no member named 'Mine' in namespace 'legacy::sub'; did you mean 'acme::sub::Mine'? |
| `alias-retargeted` | keep | caught (compile): use of undeclared identifier 'legacy' |
| `alias-u3-none-reached-stayer-view` | retarget L | **UNNOTICED** |
| `binding-get-kept` | S4 not applied: get moves | caught (compile): use of undeclared identifier 'get' |
| `binding-get-split-refused` | plain move | caught (compile): use of undeclared identifier 'get' |
| `dependency-keeps-old-root` | Status left unqualified in moved Service | caught (compile): unknown type name 'Status'; did you mean 'legacy::Status'? |
| `dependency-keeps-old-root` | ok(2) left unqualified | caught (compile): use of undeclared identifier 'ok'; did you mean 'legacy::ok'? |
| `dependent-adl-at-instantiation-refused` | qualify legacy::helper | caught (compile): no viable conversion from 'ext::Ext' to 'Dep' |
| `dependent-adl-at-instantiation-refused` | no edit | **UNNOTICED** |
| `dependent-found-set-stays-interim-refused` | no edit (unqualified) | caught (compile): use of undeclared identifier 'helper' |
| `dependent-split-context-moves-refused` | no edit (everything moves) | **UNNOTICED** |
| `dependent-split-context-moves-refused` | qualify legacy::helper | caught (compile): no viable conversion from 'acme::Mine' to 'Dep' |
| `dependent-split-context-moves-refused` | qualify acme::helper | caught (compile): no viable conversion from 'legacy::Dep' to 'Mine' |
| `dependent-split-refused` | no edit (Mine block moves, call stays) | **UNNOTICED** |
| `dependent-split-refused` | qualify legacy::helper | caught (compile): no viable conversion from 'acme::Mine' to 'Dep' |
| `dependent-split-refused` | qualify acme::helper | caught (compile): no viable conversion from 'legacy::Dep' to 'Mine' |
| `dependent-uninstantiated-witness-interim-refused` | no edit | **UNNOTICED** |
| `directive-block-scope-reach` | pair at file scope | caught (compile): reference to 'x' is ambiguous |
| `directive-captured-in-own-file-respelled` | pair, helper() not respelled | caught (compile): call to 'helper' is ambiguous |
| `directive-destination-undeclared-qualifies` | pair before acme is declared | caught (compile): expected namespace name |
| `directive-none-moves-untouched` | pair anyway | **UNNOTICED** |
| `directive-paired` | no pair | caught (compile): use of undeclared identifier 'mine'; did you mean 'acme::mine'? |
| `directive-paired` | retarget instead of pair | caught (compile): use of undeclared identifier 'dep'; did you mean 'legacy::dep'? |
| `directive-retargeted` | directive kept | caught (compile): expected namespace name |
| `friend-first-declaration-refused` | plain move, friend unqualified | caught (compile): 'secret' is a private member of 'acme::Box' |
| `friend-first-declaration-refused` | plain move, friend qualified legacy::probe | caught (compile): use of undeclared identifier 'legacy' |
| `friend-hidden-moves-with-class` | qualify the friend | caught (compile): friend declaration of 'peek' does not match any declaration in namespace 'acme' |
| `friend-qualified` | keep legacy:: | caught (compile): use of undeclared identifier 'legacy' |
| `friend-unqualified-redeclares` | keep unqualified | caught (compile): 'secret' is a private member of 'acme::Box' |
| `hazard-03-adl-moved-callee-staying-arg` | op(d) left unqualified | caught (compile): use of undeclared identifier 'op'; did you mean 'acme::op'? |
| `hazard-04-adl-staying-callee-moved-arg` | dep_fn(m) left unqualified | caught (compile): use of undeclared identifier 'dep_fn'; did you mean 'legacy::dep_fn'? |
| `hazard-05-adl-operator-split` | plain move | caught (compile): invalid operands to binary expression ('acme::Val' and 'acme::Val') |
| `hazard-06-dep-template-customisation-point` | S4 not applied | caught (compile): use of undeclared identifier 'hash_value' |
| `hazard-06-dep-template-customisation-point-uninstantiated` | S4 not applied, call respelled | **UNNOTICED** |
| `hazard-06-dep-template-customisation-point-uninstantiated` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `hazard-09-destination-collision-and-capture` | Clash moves (S5 off) | caught (compile): no member named 'g' in namespace 'acme'; did you mean 'legacy::g'? |
| `hazard-09-destination-collision-and-capture` | helper() kept | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `hazard-10-friend-and-elaborated-spec` | friend fixed, elaborated specifier left | caught (compile): cannot initialize a parameter of type 'struct DepFriend *' with an rvalue of type 'legacy: |
| `hazard-10-friend-and-elaborated-spec` | friend left | caught (compile): 'secret' is a private member of 'acme::Host' |
| `hazard-13-readonly-macro-body-refused` | plain move | caught (compile): use of undeclared identifier 'legacy' |
| `macro-pasted-refused` | plain move | caught (compile): use of undeclared identifier 'dep_val'; did you mean 'legacy::dep_val'? |
| `new-root-already-used` | moved(): helper() not ::-qualified | caught (compile): static assertion failed due to requirement 'acme::moved() == 3' |
| `new-root-already-used` | resident(): shared_val() not ::-qualified | caught (compile): static assertion failed due to requirement 'acme::resident() == 111' |
| `new-root-already-used` | clash moves (S5 off) | caught (compile): redefinition of 'clash' |
| `operator-builtin-greedy-refused` | plain move | caught (compile): static assertion failed due to requirement 'acme::g() == 3' |
| `operator-hidden-by-nearer-namespace-refused` | plain move | caught (compile): invalid operands to binary expression ('N::P' and 'N::P') |
| `operator-r6b-u6-unknown-refused` | plain move | **UNNOTICED** |
| `operator-r6b-unknown-ordinary-refused` | operator<< moves, caller stays (M4 wrap) | caught (compile): reference to overloaded function could not be resolved; did you mean to call it? |
| `operator-r6c-conversion-split` | omit legacy:: in Mine(Dep) | caught (compile): unknown type name 'Dep'; did you mean 'legacy::Dep'? |
| `operator-r6c-coroutine` | S4 not applied: operator co_await moves | **UNNOTICED** |
| `operator-r6c-defaulted-comparison` | S4 not applied: operator== moves | **UNNOTICED** |
| `operator-s4-stays-kept` | S4 not applied: operator+ moves with caller | caught (compile): invalid operands to binary expression ('legacy::Dep' and 'legacy::Dep') |
| `operator-split-refused` | move operator<<, caller stays (M4 wrap) | caught (compile): invalid operands to binary expression ('other::Stream' and 'int') |
| `operator-udir-unknown-refused` | plain move | **UNNOTICED** |
| `operator-unknown-operand-refused` | plain move, operand respelled | **UNNOTICED** |
| `planted-cpo` | cpo_fn(d) left unqualified | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `planted-greedy-operator-template` | plain move | caught (compile): static assertion failed due to requirement 'acme::sum() == 3' |
| `planted-hash-value-template` | plain move | caught (compile): static assertion failed due to requirement 'g() == 1' |
| `planted-swap-template` | plain move | caught (compile): static assertion failed due to requirement 'g() == 1' |
| `planted-to-string-template` | plain move | caught (compile): static assertion failed due to requirement 'g() == 1' |
| `range-for-adl-begin-split-refused` | plain move | caught (compile): invalid range expression of type 'acme::Range'; no viable 'begin' function available |
| `rangefor_begin` | S4 not applied: begin/end move | caught (compile): invalid range expression of type 'legacy::DepRange'; no viable 'begin' function available |
| `readonly-template-adl-split-refused` | hook and Mine both move | caught (compile): use of undeclared identifier 'hook' |
| `readonly-template-adl-split-refused` | Mine moves, hook stays (wrap) | caught (compile): use of undeclared identifier 'hook' |
| `requalify-keep-vote-two-configurations` | keep as silence: legacy::X in both configurations | caught (referent only) |
| `requalify-keep-vote-two-configurations` | keep in both configurations (X unqualified) | caught (compile): use of undeclared identifier 'X'; did you mean 'legacy::X'? |
| `requalify-r1-readonly-template-adl-split-refused` | rename block (Mine moves) | caught (compile): use of undeclared identifier 'hook' |
| `requalify-r1-readonly-user-refused` | rename block, dep untouched | caught (compile): use of undeclared identifier 'legacy' |
| `requalify-r10-root-shadowed` | no leading :: | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `requalify-r11-arrival-owned` | helper() kept | caught (compile): static assertion failed due to requirement 'acme::resident() == 1' |
| `requalify-r11-arrival-readonly-refused` | move helper | caught (compile): static assertion failed due to requirement 'acme::dep_user() == 1' |
| `requalify-r12-crossing` | edit the body (#define NS acme::) | caught (compile): no member named 'dep' in namespace 'acme'; did you mean 'legacy::dep'? |
| `requalify-r12-crossing-readonly-refused` | plain move | caught (compile): use of undeclared identifier 'legacy' |
| `requalify-r12-macro-no-edit` | edit the body (#define NS acme::) | caught (compile): no member named 'dep' in namespace 'acme'; did you mean 'legacy::dep'? |
| `requalify-r2-local-scope-kept` | qualify f() | caught (compile): static assertion failed due to requirement 'Leaf{}.via() == 4' |
| `requalify-r2c-directive` | pair anyway | **UNNOTICED** |
| `requalify-r5-captured` | helper() kept | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `s4-assoc-namespace-not-side` | S4 by same side: operator<< moves | caught (compile): invalid operands to binary expression ('Stream' and 'acme::sub::Mine') |
| `s4-dependency-template` | S4 not applied, call respelled | **UNNOTICED** |
| `s4-dependency-template` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `s4-no-root-parameter-moves` | S4 pins operator<< (stays) | caught (compile): invalid operands to binary expression ('other::Stream' and 'int') |
| `s4-pointer-parameter` | S4 not applied, call respelled | **UNNOTICED** |
| `s4-pointer-parameter` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `s4-template-argument` | S4 not applied, call respelled | **UNNOTICED** |
| `s4-template-argument` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `s4-use-holds-callee` | S4 (b) not applied | caught (compile): use of undeclared identifier 'hook' |
| `s4-use-holds-function-template` | S4 (b) not applied | caught (compile): use of undeclared identifier 'hook' |
| `s5-class-by-name` | Widget moves | caught (compile): redefinition of 'Widget' |
| `s5-function-against-object-pinned` | f moves | caught (compile): redefinition of 'f' as different kind of symbol |
| `s5-function-template-same-key-pinned` | pick moves | caught (compile): redefinition of 'pick' |
| `s5-hidden-friend-against-object-pins-class` | C moves | caught (compile): redefinition of 'describe' as different kind of symbol |
| `s5-same-signature-pinned` | compute moves | caught (compile): redefinition of 'compute' |
| `shape-s01-vector-targ-arrival` | qualify acme::process(v) (s01 POST) | caught (compile): static assertion failed due to requirement 'call() == 1' |
| `shape-s05-externc-udl` | directive kept | caught (compile): no namespace named 'literals' in namespace 'legacy'; did you mean 'acme::literals'? |
| `shape-s07-default-arg` | qualify pick | **UNNOTICED** |
| `shape-s09-macro-both` | edit the body (#define QUAL(x) acme::x) | caught (compile): use of undeclared identifier 'acme' |
| `shape-s12-dep-operator-pattern` | plain move | caught (compile): invalid operands to binary expression ('N::P' and 'N::P') |
| `two-view` | respell legacy::sub::Dep to acme::sub::Dep | caught (compile): no member named 'Dep' in namespace 'acme::sub' |
| `two-view` | Dep left unqualified in moved Mine | caught (compile): unknown type name 'Dep' |
| `two-view` | R6a (i) keep: dep_val(d) unqualified (09 minimal edit) | **UNNOTICED** |
| `udl-through-directive` | directive kept | caught (compile): use of undeclared identifier 'legacy' |
| `using-decl-captured-refused` | split the using-declaration | caught (compile): static assertion failed due to requirement 'user::g() == 1' |
| `using-decl-class-scope` | keep using | caught (compile): use of undeclared identifier 'legacy' |
| `using-decl-respelled` | keep | caught (compile): use of undeclared identifier 'legacy' |
| `using-decl-split` | respell alone | caught (compile): no matching function for call to 'f' |
| `using-decl-split` | keep | caught (compile): no matching function for call to 'f' |
| `using-decl-u2-other-side` | helper() left unqualified | caught (compile): use of undeclared identifier 'helper'; did you mean 'ext::helper'? |
