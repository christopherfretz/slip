cd $BUILD/wt/622t; L=$BUILD/622-scratch; F=crates/slip_digest/src/c_homes.rs
m() { n=$1; shift; bash $L/runt.sh $L/M-$n.log "$@"; }
sed -i 's/let told = of_namespace || emptied.contains(&u.key) || kept.contains(&u.key);/let told = of_namespace;/' $F; git diff --stat > $L/M-line.diff
m line test --no-fail-fast -p slip_cli --test verify -- wp622; git checkout -q $F
sed -i 's/let told = of_namespace || /let told = /' $F; git diff --stat > $L/M-ns.diff
m ns test --no-fail-fast -p slip_cli --test verify -- wp622; git checkout -q $F
sed -i 's/crate::local::dependent_nominee(self.w, s, d);//' crates/slip_digest/src/tree$BUILD.rs; git diff --stat > $L/M-dep.diff
m dep test --no-fail-fast -p slip_digest --test tree_spine_corpus -- attribution_differ; git checkout -q crates/slip_digest/src/tree$BUILD.rs
echo done > $L/mut2.out
