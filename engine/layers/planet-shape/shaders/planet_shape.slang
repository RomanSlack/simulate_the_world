// planet-shape shader module (contract: layers/planet-shape/README.md, Outputs).
//
// rel_offset (planet-shape-0004, Mapping point 3): the offset of a vertex from
// its anchor on the WGS84 ellipsoid, from integer finest-unit offsets and a
// relative height, without ever forming an absolute ECEF position in f32.
// Same algebra as src/offset.rs (offset_local_f32); see the module docs there.
module planet_shape;

// Per-anchor record. 112 bytes; must match `AnchorGpu` in src/offset.rs.
public struct AnchorGpu
{
    public float4 m[3]; // columns of basis^T F: face-local cube axes (1, u, v) -> anchor basis
    public float4 xy0;  // (x0, y0, u0, v0), x0 = s0 - 1/2
    public float4 zrow; // (ECEF z axis in face-local axes, z0 = ECEF z of n0)
    public float4 misc; // (|c0|, h_ref, sqrt(1 - e^2 z0^2), 0)
    public uint4 ij;    // (I0, J0, face, 0)
};

static const float WGS84_A = 6378137.0;
static const float WGS84_E2 = 0.00669437999014132;
static const float INV_FINEST = 2.3283064365386963e-10; // 2^-32

// Change of S2's quadratic u = (4/3) x (1 + |x|), x = s - 1/2, from x0 to x0 + dx.
float du_axis(float x0, float dx)
{
    float x = x0 + dx;
    if ((x >= 0.0) == (x0 >= 0.0))
        return (4.0 / 3.0) * dx * (1.0 + abs(x) + abs(x0));
    return (4.0 / 3.0) * (dx + x * abs(x) - x0 * abs(x0));
}

// Offset (metres, anchor basis) of the vertex at finest-unit offset
// (dI + sub.x, dJ + sub.y) from the anchor and at height h_ref + h_rel.
public float3 rel_offset(AnchorGpu a, int dI, int dJ, float2 sub, float h_rel)
{
    float dx = (float(dI) + sub.x) * INV_FINEST;
    float dy = (float(dJ) + sub.y) * INV_FINEST;
    float x0 = a.xy0.x, y0 = a.xy0.y, u0 = a.xy0.z, v0 = a.xy0.w;
    float3 zrow = a.zrow.xyz;
    float z0 = a.zrow.w, r0 = a.misc.x, h_ref = a.misc.y, sw0 = a.misc.z;

    float du = du_axis(x0, dx);
    float dv = du_axis(y0, dy);
    float3 c0 = float3(1.0, u0, v0);
    float3 dc = float3(0.0, du, dv);
    float delta = du * (2.0 * u0 + du) + dv * (2.0 * v0 + dv);
    float r = sqrt(r0 * r0 + delta);
    float k = -delta / (r * r0 * (r + r0)); // 1/|c| - 1/|c0|
    float3 dn = dc / r + c0 * k;
    float3 n0 = c0 / r0;
    float dz = dot(zrow, dn);
    float dw = -WGS84_E2 * dz * (2.0 * z0 + dz);
    float sw = sqrt(sw0 * sw0 + dw);
    float dg = -(dw / (sw + sw0)) / (sw * sw0); // g - g0
    float g = 1.0 / sw;
    float3 dir = dn * g + n0 * dg;
    float3 dp = (dir - zrow * (WGS84_E2 * dot(zrow, dir))) * WGS84_A;
    float3 l = dp + dn * (h_ref + h_rel) + n0 * h_rel;
    return a.m[0].xyz * l.x + a.m[1].xyz * l.y + a.m[2].xyz * l.z;
}

// ---------------------------------------------------------------------------
// GPU-driven path (core-coords-0004): one camera anchor per cube face, all in
// the camera cell's basis (src/camera.rs). A vertex at finest-unit (face, I, J)
// is at camera_rel(...) relative to the camera, in the cell basis.

// 768 bytes; must match `CameraFacesGpu` in src/camera.rs.
public struct CameraFacesGpu
{
    public AnchorGpu anchor[6];
    public float4 in_cell[6]; // xyz: camera minus anchor origin (m, cell basis); w: 1 if valid
};

// Camera-relative position (metres, camera cell basis) of the finest vertex
// (face, I, J) plus `sub` finest units, at height h_ref + h_rel. I and J are
// u32 and may wrap (the far face edge I = 2^32 is passed as 0): I - I0 is
// formed with wrapping arithmetic, which is exact while |I - I0| < 2^31.
public float3 camera_rel(CameraFacesGpu cf, uint face, uint I, uint J, float2 sub, float h_rel)
{
    AnchorGpu a = cf.anchor[face];
    int dI = int(I - a.ij.x);
    int dJ = int(J - a.ij.y);
    return rel_offset(a, dI, dJ, sub, h_rel) - cf.in_cell[face].xyz;
}

// ---------------------------------------------------------------------------
// geoid_n_gpu (planet-shape-0005, Mapping point 5): EGM2008 undulation N from a
// coarse grid of u16 posts (N = offset + scale * post), rows from 90 N
// southward, columns from 0 E eastward, pixel-is-point, both poles included.
// Same post access (longitude wrap, reflection across the poles) and the same
// interpolation as src/geoid.rs.

// 32 bytes; must match `GeoidGpu` in src/gpu.rs.
public struct GeoidGpu
{
    public uint4 dims;    // (width, height, mode: 0 bilinear / 1 bicubic, 0)
    public float4 params; // (offset m, scale m, posts per degree, 0)
};

float geoid_post(Texture2D<uint> grid, GeoidGpu g, int ix, int iy)
{
    int w = int(g.dims.x), h = int(g.dims.y);
    if (iy < 0 || iy >= h)
    {
        iy = iy < 0 ? -iy : 2 * (h - 1) - iy;
        ix += w / 2;
    }
    ix = ((ix % w) + w) % w;
    return g.params.x + g.params.y * float(grid.Load(int3(ix, iy, 0)));
}

float4 catmull_rom(float t)
{
    float t2 = t * t, t3 = t2 * t;
    return 0.5 * float4(-t3 + 2.0 * t2 - t, 3.0 * t3 - 5.0 * t2 + 2.0, -3.0 * t3 + 4.0 * t2 + t, t3 - t2);
}

// Geoid undulation N (metres) at the unit geodetic normal n (ECEF axes).
public float geoid_n_gpu(Texture2D<uint> grid, GeoidGpu g, float3 n)
{
    float lat = degrees(atan2(n.z, length(n.xy)));
    float lon = degrees(atan2(n.y, n.x));
    float res = g.params.z;
    float fx = (lon < 0.0 ? lon + 360.0 : lon) * res;
    float fy = (90.0 - lat) * res;
    float x0 = floor(fx);
    float y0 = min(floor(fy), float(g.dims.y) - 2.0);
    float tx = fx - x0, ty = fy - y0;
    int ix = int(x0), iy = int(y0);
    if (g.dims.z == 0u)
    {
        float a = lerp(geoid_post(grid, g, ix, iy), geoid_post(grid, g, ix + 1, iy), tx);
        float b = lerp(geoid_post(grid, g, ix, iy + 1), geoid_post(grid, g, ix + 1, iy + 1), tx);
        return lerp(a, b, ty);
    }
    float4 wx = catmull_rom(tx), wy = catmull_rom(ty);
    float acc = 0.0;
    for (int j = 0; j < 4; j++)
    {
        float row = 0.0;
        for (int i = 0; i < 4; i++)
            row += wx[i] * geoid_post(grid, g, ix - 1 + i, iy - 1 + j);
        acc += wy[j] * row;
    }
    return acc;
}
