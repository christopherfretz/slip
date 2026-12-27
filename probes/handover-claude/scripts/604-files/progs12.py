import pathlib
D=pathlib.Path('$NOTES/602-files')
P={d:('',{f.name:f.read_text() for f in sorted((D/d).glob('*.cpp'))}) for d in ('al-block','al-file','al-unused','al-none')}
