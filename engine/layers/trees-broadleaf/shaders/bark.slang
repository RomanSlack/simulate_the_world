// Furrowed bark of old broadleaf trunks: long interlacing ridges, broken across into plates,
// with furrows up to 4 cm deep. The relief is a height field over the stem's own coordinates.
// Near the camera the eye ray is followed into it, so ridges hide furrows and cast shadows.
// Included by broadleaf.slang after hash() and h01().
//
// The search for the nearest cells is the cost here (up to 12 hashes), so it runs only where it can
// change the answer: columns of cells that are too far are skipped, the eye ray stops at its hit,
// the sun ray where nothing can be higher, and one search also serves the points beside it (normal,
// short steps). tests/bark.rs holds this file to the plain version and counts hashes and distances.

struct Ridge
{
    float h;     // 0 floor of the furrow, 1 highest plate
    float crack; // cracks across a ridge
    float id;    // 0 to 1, one value per plate
};

// The three cells nearest to a point q: enough for the points beside it too.
struct Cells
{
    float2 at;         // q
    float2 d1, d2, d3; // from q to the cells, nearest first
    uint i1, i2, i3;   // their hashes
};

static const float CELL_LONG = 6.5;
// Furrowed cells around the stem.
static const int AROUND = 38;
// One search serves points up to this far from it (cells).
static const float REUSE = .1;

// q: cells around the stem (AROUND of them) and along it, less than AROUND past the seam.
Cells bark_cells(float2 q, uint seed)
{
    int column = int(floor(q.x));
    float fx = q.x - float(column);
    float r1 = 8.0, r2 = 8.0, r3 = 8.0;
    Cells o;
    o.at = q;
    o.d1 = 8.0;
    o.d2 = 8.0;
    o.d3 = 8.0;
    o.i1 = 0u;
    o.i2 = 0u;
    o.i3 = 0u;
    int near = fx < .5 ? -1 : 1;
    [unroll] for (int i = 0; i < 3; ++i)
    {
        int x = i == 0 ? 0 : (i == 1 ? near : -near);
        // Cells keep .1 from their borders: a column farther than the second cell changes nothing.
        float gap = x == 0 ? 0.0 : (x < 0 ? fx + .1 : 1.1 - fx);
        if (gap * gap < r2)
        {
            // Every column of cells starts at its own height, so ridges do not end in rows.
            int wrapped = column + x;
            uint col = uint(wrapped < 0 ? wrapped + AROUND : (wrapped >= AROUND ? wrapped - AROUND : wrapped));
            float up = q.y + h01(col * 747796405u ^ seed);
            int row = int(floor(up));
            [unroll] for (int y = -1; y <= 1; ++y)
            {
                uint id = hash(col * 73856093u ^ uint(row + y) * 19349663u ^ seed);
                float2 d = float2(float(x) - fx, float(row + y) - up) + .1 + .8 * (float2(float(id & 1023u), float((id >> 10) & 1023u)) / 1024.0);
                float r = dot(d, d);
                bool a = r < r1, b = r < r2, c = r < r3;
                o.d3 = b ? o.d2 : (c ? d : o.d3);
                o.i3 = b ? o.i2 : (c ? id : o.i3);
                r3 = b ? r2 : min(r, r3);
                o.d2 = a ? o.d1 : (b ? d : o.d2);
                o.i2 = a ? o.i1 : (b ? id : o.i2);
                r2 = a ? r1 : min(r, r2);
                o.d1 = a ? d : o.d1;
                o.i1 = a ? id : o.i1;
                r1 = min(r, r1);
            }
        }
    }
    return o;
}

// The relief at q, near the point of c.
Ridge ridge_at(Cells c, float2 q)
{
    float2 by = q - c.at;
    float2 d1 = c.d1 - by, d2 = c.d2 - by, d3 = c.d3 - by;
    float r1 = dot(d1, d1), r2 = dot(d2, d2), r3 = dot(d3, d3);
    // The nearest of the three, and the nearer of the others.
    bool a = r2 < r1;
    float2 first = a ? d2 : d1, second = a ? d1 : d2;
    float f = min(r1, r2), s = max(r1, r2);
    uint own = a ? c.i2 : c.i1;
    bool b = r3 < f;
    second = b ? first : (r3 < s ? d3 : second);
    s = b ? f : min(s, r3);
    first = b ? d3 : first;
    own = b ? c.i3 : own;
    f = min(f, r3);
    // Distance to the furrow in ridge widths: a cell is CELL_LONG times longer than wide.
    float edge = (s - f) / max(2.0 * length((first - second) * float2(1.0, 1.0 / CELL_LONG)), 1e-3);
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

// The cells for q: those of c if it lies close enough.
Cells cells_near(Cells c, float2 q, float limit, uint seed)
{
    float2 d = abs(q - c.at);
    if (max(d.x, d.y) > limit)
        c = bark_cells(q, seed);
    return c;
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
Furrows bark_furrows(float2 q, float3 gx, float3 gy, float3 n, float3 v, float3 l, float relief, float near, float2 span, uint seed)
{
    Furrows o;
    o.lit = 1.0;
    Cells c;
    if (near > 0.0)
    {
        // Shift of q from the top of the relief to its floor along the eye ray.
        float nv = dot(n, v);
        float3 t = (v - n * nv) * (-relief * near / max(nv, .3));
        float2 dq = float2(dot(gx, t), dot(gy, t));
        float2 top = q;
        float before = 1.0;
        bool hit = false;
        c = bark_cells(q + dq * (1.0 / 6.0), seed);
        // The floor (k = 6) always hits.
        [unroll] for (int k = 1; k <= 6; ++k)
        {
            if (!hit)
            {
                float s = float(k) / 6.0;
                c = cells_near(c, top + dq * s, REUSE, seed);
                float gap = 1.0 - s - ridge_at(c, top + dq * s).h;
                if (gap <= 0.0)
                {
                    if (k == 1)
                        before = 1.0 - ridge_at(c, top).h;
                    q = top + dq * (s - (1.0 / 6.0) * (-gap / max(before - gap, 1e-4)));
                    hit = true;
                }
                before = gap;
            }
        }
        c = cells_near(c, q, REUSE, seed);
    }
    else
        c = bark_cells(q, seed);
    o.r = ridge_at(c, q);
    float2 e = max(span, float2(.07, .05));
    float2 qx = q + float2(e.x, 0.0), qy = q + float2(0.0, e.y);
    float hx = (ridge_at(cells_near(c, qx, 1.5 * REUSE, seed), qx).h - o.r.h) / e.x;
    float hy = (ridge_at(cells_near(c, qy, 1.5 * REUSE, seed), qy).h - o.r.h) / e.y;
    float3 slope = relief * (hx * gx + hy * gy);
    o.n = normalize(n - slope * min(1.0, 2.0 / max(length(slope), 1e-4)));
    float nl = dot(n, l);
    // Ridges between the point and the sun, unless it faces away from it anyway.
    if (near > 0.0 && nl > 0.02 && dot(o.n, l) > 0.0)
    {
        float3 t = (l - n * nl) * (relief * near / max(nl, .2));
        float2 dq = float2(dot(gx, t), dot(gy, t));
        float over = 0.0;
        [unroll] for (int k = 1; k <= 3; ++k)
        {
            float s = (1.0 - o.r.h) * float(k) / 3.5;
            // No ridge is higher than 1, and .25 is full shade.
            if (over < min(.25, 1.0 - o.r.h - s))
            {
                c = cells_near(c, q + dq * s, REUSE, seed);
                over = max(over, ridge_at(c, q + dq * s).h - o.r.h - s);
            }
        }
        o.lit = 1.0 - saturate(4.0 * over);
    }
    o.open = .45 + .55 * o.r.h;
    return o;
}
