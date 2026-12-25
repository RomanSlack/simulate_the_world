#!/bin/bash
# On the pod: render poses for several STW_TH settings. sweep.sh OUT "owner up" SET1 SET2 ...
o=$1; v=$2; shift 2; i=0
for t in "$@"; do i=$((i+1)); STW_TH=$t STW_CLOUDS_THERMALS=1 layers/clouds/tools/photo/views.sh "$o/$i" $v; done
python3 - "$o" $i $v <<'P'
import sys
from PIL import Image
o,n,v=sys.argv[1],int(sys.argv[2]),sys.argv[3:]
im=Image.new('RGB',(804*len(v),454*n))
for k in range(n):
    for j,x in enumerate(v):
        try: im.paste(Image.open(f'{o}/{k+1}/{x}.jpg').resize((800,450)),(j*804,k*454))
        except OSError: pass
im.save(o+'/sweep.jpg',quality=88)
P
