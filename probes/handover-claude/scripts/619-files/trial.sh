cd $BUILD/619-scratch/a; export J=5 STD=c++20,c++23; M=t,tw
python3 sm.py tr1 $M ord,lad,ver fail start_bound
python3 sm.py tr2 $M ord,lad,ver forms cache_ start_bound start_vartempl
python3 sm.py tr3 $M ord,lad,ver seven
python3 sm.py tr4 $M ord,lad,ver fail,forms
python3 sm.py tr5 $M ord,lad,ver twins,twins2,twins3,na
