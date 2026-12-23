# WP-636 probe: a block-scope alias of a namespace that both sides have

`m.cpp` moves `legacy` to `acme`; `policy` keeps `legacy::sub::h`. A specialization written
outside its namespace has `namespace q = sub; return q::h() * 10;` in a member's body.

After the move `sub` inside `acme::S<int>` finds `acme::sub`, which has no `h`. The image would
be right if `S`, with its specialization, stayed. The engine has no step that proposes this.

## Results

6 declarations, moves / stays. The same at C++17, C++20 and C++23, built with clang++-19
and g++-14.

| Mode | Slip at | Moves / stays | Stop reason | Value before | Value after |
|---|---|---|---|---|---|
| ordinary | main `ed4c90c1aa` | 0 / 6 | `base_verified` | 80 | nothing published |
| site ladders | main `ed4c90c1aa` | 0 / 6 | `base_verified` | 80 | nothing published |
| site ladders | WP-577 `5535113deb` | 3 / 3 | published | 80 | 80 |
| judged engine | WP-584 `800486218a` | 0 / 6 | `rejected` | 80 | nothing published |

With WP-577 the ladders keep `S`, its specialization, and `h`. The ordinary mode still moves
nothing, and so does the engine when WP-577 is merged into it.

What the engine prints:

```
judged control: rejected, 1 judgment(s)
rejected m.cpp rows=1
  diagnostic at m.cpp:259
```

Offset 259 is the `h` of `q::h`. The rounds file has one refutation for it: reason
`diagnostic`, blame `unedited`, target 259..263, message
`no member named 'h' in namespace 'acme::sub'`. The census gives the policy for `h` and
`-:abandoned` for the other five.

## Commands

In a copy of this folder, with `SLIP` naming the binary. The output goes outside the folder,
since a run ends when an owned folder holds files that no unit reads.

```sh
cat > compile_commands.json <<J
[{"directory": "$PWD", "file": "$PWD/m.cpp",
  "arguments": ["clang++-19", "-std=c++23", "-c", "$PWD/m.cpp"]}]
J
export SLIP_HARNESS=1
out=$(mktemp -d); mkdir $out/ord $out/lad $out/eng
common="migrate run --from legacy --to acme -j 1 --db $PWD/compile_commands.json --owned $PWD
  --policy $PWD/policy --relative-to $PWD"

# ordinary
$SLIP $common --store $out/ord/st --patch $out/ord/p --summary $out/ord/s.json --rounds-dir $out/ord/rd
# site ladders
$SLIP $common --store $out/lad/st --patch $out/lad/p --summary $out/lad/s.json --rounds-dir $out/lad/rd \
  --site-ladders --judge-rounds 10
# judged engine
$SLIP $common --store $out/eng/st --patch $out/eng/p --summary $out/eng/s.json --rounds-dir $out/eng/rd \
  --judged-control --judge-rounds 40

# value of the source: 80
clang++-19 -std=c++23 -w m.cpp -o $out/before && $out/before; echo $?
g++-14 -std=c++23 -w m.cpp -o $out/before && $out/before; echo $?
```

For the value after, apply the patch `p` to a copy with `patch -p0` and build it the same way.
