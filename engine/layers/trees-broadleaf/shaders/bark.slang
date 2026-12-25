// Furrowed bark of old broadleaf trunks: long interlacing ridges, broken across into plates,
// with furrows up to 4 cm deep. The relief is a height field over the stem's own coordinates.
// Near the camera the eye ray is followed into it, so ridges hide furrows and cast shadows.
// Included by broadleaf.slang after hash() and h01().

struct Ridge
{
    float h;     // 0 floor of the furrow, 1 highest plate
    float crack; // cracks across a ridge
    float id;    // 0 to 1, one value per plate
};

static const float CELL_LONG = 6.5;

// q: cells around the stem (`around` of them) and along it.
Ridge bark_ridge(float2 q, int around, uint seed)
{
    int column = int(floor(q.x));
    float fx = q.x - float(column);
    float first = 8.0, second = 8.0;
    float2 d1 = 0.0, d2 = 0.0;
    uint own = 0u;
    [unroll] for (int x = -1; x <= 1; ++x)
    {
        // Every column of cells starts at its own height, so ridges do not end in rows.
        uint col = uint((column + x + 2 * around) % around);
        float up = q.y + h01(col * 747796405u ^ seed);
        int row = int(floor(up));
        [unroll] for (int y = -1; y <= 1; ++y)
        {
            uint id = hash(col * 73856093u ^ uint(row + y) * 19349663u ^ seed);
            float2 d = float2(float(x) - fx, float(row + y) - up) + .1 + .8 * (float2(id & 1023u, (id >> 10) & 1023u) / 1024.0);
            float r = dot(d, d);
            bool nearest = r < first;
            d2 = nearest ? d1 : (r < second ? d : d2);
            second = nearest ? first : min(second, r);
            d1 = nearest ? d : d1;
            own = nearest ? id : own;
            first = min(r, first);
        }
    }
    // Distance to the furrow in ridge widths: a cell is CELL_LONG times longer than wide.
    float edge = (second - first) / max(2.0 * length((d1 - d2) * float2(1.0, 1.0 / CELL_LONG)), 1e-3);
    float ridge = smoothstep(.02, .27, edge);
    float y = q.y * 3.3 + 7.0 * h01(own);
    float k = floor(y);
    uint plate = hash(own ^ uint(int(k)) * 2654435761u);
    float across = min(y - k, 1.0 - y + k);
    Ridge o;
    o.id = float(plate & 1023u) / 1024.0;
    o.crack = (1.0 - smoothstep(.02, .10, across)) * ((plate >> 10) % 5u > 1u ? 1.0 : 0.0) * ridge;
    o.h = saturate(ridge * (.72 + .28 * o.id) - .2 * o.crack);
    return o;
}

struct Furrows
{
    Ridge r;
    float3 n;   // normal with the relief
    float lit;  // sun that reaches the point past the ridges
    float open; // share of the sky it sees
};

// q as above; gx, gy: gradients of q over the surface (cells per m); n: smooth normal; v, l: unit
// vectors to the eye and the sun; relief: depth of the furrows (m); near: 1 follows the eye ray.
Furrows bark_furrows(float2 q, float3 gx, float3 gy, float3 n, float3 v, float3 l, float relief, float near, float2 span, int around, uint seed)
{
    Furrows o;
    o.lit = 1.0;
    if (near > 0.0)
    {
        // Shift of q from the top of the relief to its floor along the eye ray.
        float nv = dot(n, v);
        float3 t = (v - n * nv) * (-relief * near / max(nv, .3));
        float2 dq = float2(dot(gx, t), dot(gy, t));
        float before = 1.0 - bark_ridge(q, around, seed).h;
        float at = 0.0;
        bool hit = before <= 0.0;
        [unroll] for (int k = 1; k <= 6; ++k)
        {
            float s = float(k) / 6.0;
            float gap = 1.0 - s - bark_ridge(q + dq * s, around, seed).h;
            if (!hit && gap <= 0.0)
            {
                at = s - (1.0 / 6.0) * (-gap / max(before - gap, 1e-4));
                hit = true;
            }
            before = gap;
        }
        q += dq * at;
    }
    o.r = bark_ridge(q, around, seed);
    float nl = dot(n, l);
    if (near > 0.0 && nl > 0.02)
    {
        float3 t = (l - n * nl) * (relief * near / max(nl, .2));
        float2 dq = float2(dot(gx, t), dot(gy, t));
        float over = 0.0;
        [unroll] for (int k = 1; k <= 3; ++k)
        {
            float s = (1.0 - o.r.h) * float(k) / 3.5;
            over = max(over, bark_ridge(q + dq * s, around, seed).h - o.r.h - s);
        }
        o.lit = 1.0 - saturate(4.0 * over);
    }
    float2 e = max(span, float2(.07, .05));
    float hx = (bark_ridge(q + float2(e.x, 0.0), around, seed).h - o.r.h) / e.x;
    float hy = (bark_ridge(q + float2(0.0, e.y), around, seed).h - o.r.h) / e.y;
    float3 slope = relief * (hx * gx + hy * gy);
    o.n = normalize(n - slope * min(1.0, 2.0 / max(length(slope), 1e-4)));
    o.open = .45 + .55 * o.r.h;
    return o;
}
