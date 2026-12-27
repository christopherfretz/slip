cd $BUILD/606-scratch
SLIP_619=urn J=5 python3 m4.py smurn $BUILD/606-scratch/slip-mut off ord small,ue
for sw in urn r rn u; do for std in 20 23; do
 [ "$sw$std" = u23 ] && continue
 SLIP_619=$sw J=6 python3 m4.py a${sw}$std $BUILD/606-scratch/slip-mut set ord,lad attack,attack2 -std c++$std
done; done
echo ALL-DONE
