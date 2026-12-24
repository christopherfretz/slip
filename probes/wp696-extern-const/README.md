An attribute on a block-scope redeclaration that only an instantiation makes (WP-696).

`before.cpp` moves from `legacy` to `acme` and becomes `after.cpp`. In the new
image the call of `touch` tries `acme::touch(const K<int> &)`, which completes
`K<int>` and instantiates `go`, whose block-scope declaration says that `probe`
is `const`. Main (01ba21a98e) publishes the image. `twin/` is the same without
the attribute. Run: `bash run.sh clang++-19 clang++-22 g++-13 g++-14`.
