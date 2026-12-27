# gate3 <slip>: the trial's gate, row 9 off as the joint run has it
B=$1; O=$BUILD/799t-scratch/gate3b; mkdir -p $O/un; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO
export SLIP_MUT_ADL=none
python3 $BUILD/799t-scratch/trait.py $B $O/trait > $O/trait.log 2>&1 &
(X_BIN=$B WORK=$O/un SLIP_TRIAL_ROWS=$O/un.rows python3 $BUILD/799t-scratch/un14.py -b mine -m engine -s 17,20,23 right v-twin v-grow twin-noinst twin-using > $O/un.log 2>&1) &
SLIP_TRIAL_ROWS=$O/gate.rows bash $BUILD/f7/hv/gate.sh $B
wait; echo "GATE all done" >> $O/done
