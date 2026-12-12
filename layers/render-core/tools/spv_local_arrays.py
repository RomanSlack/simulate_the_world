# Count function-scope variables in SPIR-V modules, weighted by element count (arrays).
import struct, sys, glob, os, collections
def audit(path):
    b = open(path,'rb').read()
    w = struct.unpack('<%dI' % (len(b)//4), b)
    if w[0] != 0x07230203: return None
    i = 5; types = {}; consts = {}; ptr = {}; names = {}; out = []
    while i < len(w):
        n = w[i] >> 16; op = w[i] & 0xffff; a = w[i+1:i+n]
        if op == 43 and len(a) >= 3: consts[a[1]] = a[2]          # OpConstant
        elif op == 28: types[a[0]] = ('arr', a[1], a[2])        # OpTypeArray
        elif op == 30: types[a[0]] = ('struct', list(a[1:]))
        elif op == 23: types[a[0]] = ('vec', a[1], a[2])
        elif op == 24: types[a[0]] = ('vec', a[1], a[2])
        elif op == 32: ptr[a[0]] = (a[1], a[2])                 # OpTypePointer sc, type
        elif op == 59 and len(a) >= 3 and a[2] == 7: out.append(a[0])   # OpVariable Function
        i += n
    def words(t, depth=0):
        k = types.get(t)
        if k is None or depth > 20: return 1
        if k[0] == 'arr': return consts.get(k[2], 1) * words(k[1], depth+1)
        if k[0] == 'struct': return sum(words(m, depth+1) for m in k[1])
        if k[0] == 'vec': return k[2] * words(k[1], depth+1)
        return 1
    def has_arr(t, depth=0):
        k = types.get(t)
        if k is None or depth > 20: return False
        if k[0] == 'arr': return True
        if k[0] == 'struct': return any(has_arr(m, depth+1) for m in k[1])
        return False
    nvar = 0; narr = 0; arr_words = 0
    for rt in out:
        pass
    return out, types, ptr, words, has_arr
res = []
for p in sys.argv[1:]:
    b = open(p,'rb').read()
    w = struct.unpack('<%dI' % (len(b)//4), b)
    if not w or w[0] != 0x07230203: continue
    i = 5; types = {}; consts = {}; ptr = {}; fvars = []
    while i < len(w):
        n = w[i] >> 16; op = w[i] & 0xffff; a = w[i+1:i+n]
        if n == 0: break
        if op == 43 and len(a) >= 3: consts[a[1]] = a[2]
        elif op == 28: types[a[0]] = ('arr', a[1], a[2])
        elif op == 30: types[a[0]] = ('struct', list(a[1:]))
        elif op in (23, 24): types[a[0]] = ('vec', a[1], a[2])
        elif op == 32: ptr[a[0]] = a[2]
        elif op == 59 and len(a) >= 3 and a[2] == 7: fvars.append(a[0])
        i += n
    def words(t, d=0):
        k = types.get(t)
        if k is None or d > 20: return 1
        if k[0] == 'arr': return consts.get(k[2], 1) * words(k[1], d+1)
        if k[0] == 'struct': return sum(words(m, d+1) for m in k[1])
        if k[0] == 'vec': return k[2] * words(k[1], d+1)
        return 1
    def has_arr(t, d=0):
        k = types.get(t)
        if k is None or d > 20: return False
        if k[0] == 'arr': return True
        if k[0] == 'struct': return any(has_arr(m, d+1) for m in k[1])
        return False
    arrs = [ptr.get(v) for v in fvars if has_arr(ptr.get(v))]
    res.append((sum(words(t) for t in arrs), len(arrs), len(fvars), p))
for r in sorted(res, reverse=True):
    if r[1]: print("%7d words in %4d arrays (%5d fn vars)  %s" % r)
print("modules scanned:", len(res), "with arrays:", sum(1 for r in res if r[1]))
