# WP-5229 slice root replay

Measure the final fold for Slip `ee2a102487f8044841a91ed82061388ed1b0b0be`, Kiln
`b2f3c93318877aee8810936062fa7416e21bbe7b` using its original retained store.
The program opens the store for shared access, uses the unchanged round-zero
survey and reads the pin part from the round-five basis. It requires the
unchanged recomputation to reproduce the exact basis digest
`44ed1f88c2ffbafeed24a8d17f36343355974ba2142ac7322fcc4e2475872fe1`
before running counterfactuals. The round report separately records
`aed40928ef066ca66d63263b426e65e745019b459f8d68bc7dba1c4742ae7d27`
as its `basis_id`. No source parse or migration edits are involved.

Link `replay.rs` with `slip_model`, `slip_exec`, and `slip_reduce` from the
build used for the measured revision. Invoke it as follows.

```sh
./replay "$MEASUREMENT_STORE" 5 \
  d15887cde2468208b400fed78f2596d378ec5fd14be597ca68c8009e80c53582 \
  89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461 \
  evidence/200-root-census/first-two.txt > root-marginals.tsv 2> root-marginals.log
```

`first-two.txt` covers the two largest recorded root paths. The full
`ranked-roots.txt` covers the top 20 plus a tie. The TSV includes owned
stayers that become movers with no pins as `no_pins`, with one pin omitted
as `without`, and those still held by each root alone as `alone`. A fold
error in a counterfactual remains an error row. Publish the TSV and log,
which carry entity and basis keys but no corpus source files.

`census.py` traces the published `store-noblobs.tgz` ledgers. The EDTS helper
`pin-sites.rs` links against `slip_model` and takes the round EDTS files as
arguments. Save its output as `pin-sites.tsv` in the extracted store's parent
beside `summary.json`, then pass that directory to `census.py`.

`root-groups.txt` adds two site-level checks after the first two roots. The
BitmaskEnum operator refusal at `7170..7208` contributed seven keys in its join
round. Check that whole site together, then the site together with the five
YAMLTraits.cpp refusal sites that contribute the `yaml::IO` key.
