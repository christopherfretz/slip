# m4.sh <out> <j>: ff.sh on main's image of round 4 (overlay 4bff8fbe, declared 78d416e5), taken from the run's store by copy; $PAT chooses readers
mapfile -t O < $BUILD/713c-scratch/r/713c-closure3b/sides.txt; k=(); for a in "${O[@]}"; do [ "$a" = --compiler ] && break; k+=("$a"); done
CW=--closed-world bash $BUILD/802-scratch/ends/ff.sh $BUILD/802-scratch/ends/m4 ${DB:-$BUILD/755-scratch/db13gp-closure-all.json} $1 $2 "${k[@]}"
