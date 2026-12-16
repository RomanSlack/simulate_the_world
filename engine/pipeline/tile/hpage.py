"""`stw.hpage/1` page encode and decode (contract: pipeline/README.md, Outputs).

Header, little-endian, 64 bytes:

    magic "STWP", version u16 = 1, layer u16
    face u8, level u8, i u32, j u32       page key P; samples are cells of level P.level + 8
    n u16 = 256, border u16 = 2           (n + 2 border)^2 samples, row-major, j outer
    dtype u8 (1 u16, 2 u8, 3 f32), codec u8
    offset f64, scale f64                 height: h = offset + scale * q (metres, ellipsoidal)
    build_id u64, source_mask u32, 12 reserved zero bytes

Additions made by data-pipeline-0004 (documented in the README contract):
- u16 height pages reserve q = 65535 as "no data" (no source covers the sample); f32 pages
  use NaN. Readers must mask it.
- codec 1 = zstd of the raw little-endian samples (u8 and f32 pages always use it).
  codec 2 (u16 only) = zstd of: the 2D Lorenzo residual r[j,i] = q[j,i] - q[j,i-1] - q[j-1,i]
  + q[j-1,i-1] (neighbours outside the page read as 0) in mod 2^16 arithmetic, mapped to
  zigzag u16 z = 2r (r >= 0) or -2r - 1 (r < 0) with r taken in [-32768, 32767], then split
  into byte planes: all SIDE^2 high bytes (z >> 8) row-major, then all SIDE^2 low bytes.
  If the page has no-data samples, those q are first replaced by the nearest valid sample to
  their left in the row (else the page median), and a bit mask (numpy packbits, row-major,
  1 = no data, ceil(SIDE^2 / 8) bytes) follows the two planes. Decode: unshuffle, unzigzag,
  2D prefix sum mod 2^16, then set masked samples to 65535.
  Measured on 16 Ethiopian highland pages (GLO-90, scale 1/8 m): codec 1 12 to 15, Lorenzo
  without planes 8.2, codec 2 6.7 bits/sample (order-0 entropy of the residual 6.6).
"""
import struct

import numpy as np
import zstandard as zstd

MAGIC = b"STWP"
VERSION = 1
HEADER = struct.Struct("<4sHHBBIIHHBBddQI12x")
assert HEADER.size == 64
N, BORDER = 256, 2
SIDE = N + 2 * BORDER
DT_U16, DT_U8, DT_F32 = 1, 2, 3
CODEC_ZSTD, CODEC_LORENZO_ZSTD = 1, 2
NODATA_U16 = 65535
LAYER_HEIGHT, LAYER_ROUGHNESS, LAYER_PROVENANCE = 1, 2, 3
ZSTD_LEVEL = 9   # measured: level 19 is within 1% of 9 on byte planes and 15x slower

_cctx = None
_dctx = zstd.ZstdDecompressor()


def _compressor():
    global _cctx
    if _cctx is None:
        _cctx = zstd.ZstdCompressor(level=ZSTD_LEVEL)
    return _cctx


def _lorenzo_fwd(q):
    """q: (S, S) uint16 -> residual uint16 (mod 2^16), zigzag mapped."""
    a = q.astype(np.int32)
    p = np.zeros_like(a)
    p[:, 1:] += a[:, :-1]
    p[1:, :] += a[:-1, :]
    p[1:, 1:] -= a[:-1, :-1]
    r = (a - p) & 0xFFFF
    r = np.where(r >= 0x8000, r - 0x10000, r)          # signed in [-32768, 32767]
    z = np.where(r >= 0, 2 * r, -2 * r - 1)             # zigzag
    return z.astype(np.uint16)


def _planes(z):
    return (z >> 8).astype(np.uint8).tobytes() + (z & 255).astype(np.uint8).tobytes()


def _unplanes(b, side):
    n = side * side
    hi = np.frombuffer(b[:n], dtype=np.uint8).astype(np.uint16)
    lo = np.frombuffer(b[n:2 * n], dtype=np.uint8).astype(np.uint16)
    return ((hi << 8) | lo).reshape(side, side)


def _lorenzo_inv(z):
    z = z.astype(np.int64)
    r = np.where(z & 1, -(z >> 1) - 1, z >> 1)
    # q = cumsum over both axes of r (mod 2^16): the Lorenzo predictor is the 2D difference
    q = np.cumsum(np.cumsum(r, axis=0), axis=1) & 0xFFFF
    return q.astype(np.uint16)


def encode(key, q, offset, scale, layer=LAYER_HEIGHT, dtype=DT_U16, codec=CODEC_LORENZO_ZSTD,
           build_id=0, source_mask=0):
    """key = (face, level, i, j) of the page; q = (SIDE, SIDE) array (uint16 / uint8 / float32)."""
    face, level, i, j = key
    if q.shape != (SIDE, SIDE):
        raise ValueError(f"page samples must be {SIDE}x{SIDE}, got {q.shape}")
    if dtype == DT_U16:
        q = np.ascontiguousarray(q, dtype="<u2")
        if codec == CODEC_LORENZO_ZSTD:
            nod = q == NODATA_U16
            if nod.any():
                # fill no-data with a nearby valid value for prediction (row-wise forward fill)
                filled = _fill_nodata(q, nod)
                body = _planes(_lorenzo_fwd(filled)) + np.packbits(nod).tobytes()
            else:
                body = _planes(_lorenzo_fwd(q))
        else:
            body = q.tobytes()
    elif dtype == DT_U8:
        body = np.ascontiguousarray(q, dtype="u1").tobytes()
        codec = CODEC_ZSTD
    elif dtype == DT_F32:
        body = np.ascontiguousarray(q, dtype="<f4").tobytes()
        codec = CODEC_ZSTD
    else:
        raise ValueError(f"dtype {dtype}")
    hdr = HEADER.pack(MAGIC, VERSION, layer, face, level, i, j, N, BORDER, dtype, codec,
                      float(offset), float(scale), build_id & 0xFFFFFFFFFFFFFFFF, source_mask)
    return hdr + _compressor().compress(body)


def _fill_nodata(q, nod):
    f = q.copy()
    valid = ~nod
    if not valid.any():
        f[:] = 0
        return f
    # nearest valid sample to the left in the row, else the page median: deterministic
    idx = np.where(valid, np.arange(SIDE)[None, :], 0)
    np.maximum.accumulate(idx, axis=1, out=idx)
    rowfill = np.take_along_axis(q, idx, axis=1)
    rowvalid = np.take_along_axis(valid, idx, axis=1)
    f = np.where(nod, rowfill, q)
    still = nod & ~rowvalid
    if still.any():
        fallback = int(np.median(q[valid]))
        f[still] = fallback
    return f


def decode_header(buf):
    (magic, ver, layer, face, level, i, j, n, border, dtype, codec, offset, scale, build_id,
     source_mask) = HEADER.unpack_from(buf, 0)
    if magic != MAGIC or ver != VERSION:
        raise ValueError("not an stw.hpage/1 page")
    return dict(layer=layer, key=(face, level, i, j), n=n, border=border, dtype=dtype, codec=codec,
                offset=offset, scale=scale, build_id=build_id, source_mask=source_mask)


def decode(buf):
    """-> (header dict, raw samples (SIDE, SIDE) in stored dtype)."""
    h = decode_header(buf)
    side = h["n"] + 2 * h["border"]
    body = _dctx.decompress(buf[HEADER.size:])
    if h["dtype"] == DT_U16:
        if h["codec"] == CODEC_LORENZO_ZSTD:
            q = _lorenzo_inv(_unplanes(body, side))
            if len(body) > side * side * 2:
                nod = np.unpackbits(np.frombuffer(body[side * side * 2:], dtype=np.uint8),
                                    count=side * side).reshape(side, side).astype(bool)
                q[nod] = NODATA_U16
        else:
            q = np.frombuffer(body, dtype="<u2").reshape(side, side).copy()
    elif h["dtype"] == DT_U8:
        q = np.frombuffer(body, dtype="u1").reshape(side, side).copy()
    else:
        q = np.frombuffer(body, dtype="<f4").reshape(side, side).copy()
    return h, q


def decode_heights(buf):
    """-> (header, float64 heights with NaN for no data)."""
    h, q = decode(buf)
    if h["dtype"] == DT_U16:
        out = h["offset"] + h["scale"] * q.astype(np.float64)
        out[q == NODATA_U16] = np.nan
    elif h["dtype"] == DT_F32:
        out = q.astype(np.float64)
    else:
        out = q.astype(np.float64)
    return h, out
