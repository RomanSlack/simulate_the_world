"""Joins clouds of several libraries into one: python3 join.py OUT.bin A.bin:0,1,2 B.bin:3,4 ..."""
import struct, sys
import numpy as np

metas, bricks = [], []
for arg in sys.argv[2:]:
    name, which = arg.rsplit(':', 1)
    b = open(name, 'rb').read()
    head = struct.unpack('<5If', b[8:32])
    c, ages, side, _, tall, _ = head
    v = np.frombuffer(b, np.uint8, offset=32 + 16 * c).reshape(tall, ages * side, c, side)
    for i in map(int, which.split(',')):
        metas.append(b[32 + 16 * i: 48 + 16 * i])
        bricks.append(v[:, :, i])
atlas = np.stack(bricks, 2)
open(sys.argv[1], 'wb').write(b'STWCLIB1' + struct.pack('<5If', len(metas), *head[1:]) + b''.join(metas) + atlas.reshape(tall, ages * side, -1).tobytes())
print(len(metas), 'clouds')
