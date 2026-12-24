#!/bin/bash
# sum.sh <dir>: the two figures, each parameter and each unit counted once over all images and rounds
cat "$1"/*.txt | awk -F'\t' '$1=="UNIT"{r++; u[$2]=1; n=split($4,a," "); if(!($2 in d)||a[n]>d[$2])d[$2]=a[n]} $1=="SEVERAL"{p[$2"#"$3]=1; if($4=="lambda true")l[$2"#"$3]=1}
END{n=0;for(k in u)n++; printf "units read: %d (in %d digest runs)\n",n,r; s=0;for(k in d)s+=d[k]; printf "parameters with a default, summed over units: %d\n",s; n=0;for(k in p)n++; m=0;for(k in l)m++; printf "(1) parameters with several defaults: %d\n(2) of those with a lambda in a default: %d\n",n,m}'
