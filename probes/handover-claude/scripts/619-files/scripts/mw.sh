mk(){ printf '#!/bin/sh\nZZ_MUT=%s exec $BUILD/619-scratch/a/slip-%s "$@"\n' $2 $3 > $BUILD/619-scratch/a/slip-$1; chmod +x $BUILD/619-scratch/a/slip-$1; }
mk n4 n zz4; mk n4s ns zz4; mk r24y cvy zz4; mk r24Y cvyY zz4; mk r24sY cvsyY zz4; mk r2s4 cs zz4; mk r3s4 xs zz4
