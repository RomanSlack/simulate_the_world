// CPU twin of the furrowed bark: the text of shaders/bark.slang (written to bark.inc by bark.rs) beside the
// plain version it replaced (13 full searches of nine cells per near pixel), on a trunk seen from several distances.
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <algorithm>
#include <vector>
typedef unsigned uint;
struct float2{float x,y;float2(float a=0):x(a),y(a){}float2(float a,float b):x(a),y(b){}};
struct float3{float x,y,z;float3(float a=0):x(a),y(a),z(a){}float3(float a,float b,float c):x(a),y(b),z(c){}};
#define OP(o) inline float2 operator o(float2 a,float2 b){return{a.x o b.x,a.y o b.y};} inline float3 operator o(float3 a,float3 b){return{a.x o b.x,a.y o b.y,a.z o b.z};}\
 inline float2 operator o(float2 a,float b){return a o float2(b);} inline float2 operator o(float a,float2 b){return float2(a) o b;}\
 inline float3 operator o(float3 a,float b){return a o float3(b);} inline float3 operator o(float a,float3 b){return float3(a) o b;}
OP(+) OP(-) OP(*) OP(/)
inline float2&operator+=(float2&a,float2 b){a=a+b;return a;}
inline float min(float a,float b){return a<b?a:b;} inline float max(float a,float b){return a>b?a:b;}
inline float2 max(float2 a,float2 b){return{max(a.x,b.x),max(a.y,b.y)};}
inline float saturate(float x){return min(max(x,0),1);}
inline float smoothstep(float a,float b,float x){float t=saturate((x-a)/(b-a));return t*t*(3-2*t);}
inline float lerp(float a,float b,float t){return a+(b-a)*t;} inline float3 lerp(float3 a,float3 b,float t){return a+(b-a)*t;}
inline float frac(float x){return x-floorf(x);}
static long HASHES,DISTS;
inline float dot3(float3 a,float3 b){return a.x*b.x+a.y*b.y+a.z*b.z;}
inline float dot(float3 a,float3 b){return dot3(a,b);} inline float dot(float2 a,float2 b){++DISTS;return a.x*b.x+a.y*b.y;}
inline float length(float2 a){return sqrtf(a.x*a.x+a.y*a.y);} inline float length(float3 a){return sqrtf(dot(a,a));}
inline float3 normalize(float3 a){return a/length(a);}
inline uint hash(uint x){++HASHES;x^=x>>16;x*=0x7feb352du;x^=x>>15;x*=0x846ca68bu;x^=x>>16;return x;}
inline float h01(uint x){return float(hash(x)>>8)*(1.0f/16777216.0f);}
inline float abs(float x){return fabsf(x);}
inline float2 abs(float2 a){return{fabsf(a.x),fabsf(a.y)};}
inline float3 cross(float3 a,float3 b){return{a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x};}
inline float3 operator-(float3 a){return a*-1;}
static long NH;
inline float wood_noise(float3 p,uint seed){int c[3]={(int)floorf(p.x),(int)floorf(p.y),(int)floorf(p.z)};float t[3]={frac(p.x),frac(p.y),frac(p.z)};for(float&x:t)x=x*x*(3-2*x);float v=0;long keep=HASHES;
 for(int k=0;k<8;k++){int b[3]={k&1,(k>>1)&1,k>>2};float w=1;for(int j=0;j<3;j++)w*=b[j]?t[j]:1-t[j];v+=w*h01(seed^((uint)(c[0]+b[0])*73856093u)^((uint)(c[1]+b[1])*19349663u)^((uint)(c[2]+b[2])*83492791u));}
 NH+=8;HASHES=keep;return 2*v-1;}
inline float2 min(float2 a,float2 b){return{min(a.x,b.x),min(a.y,b.y)};}
// The plain version: valley-trees 35f0d806, unchanged.
namespace plain {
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
    for (int x = -1; x <= 1; ++x)
    {
        // Every column of cells starts at its own height, so ridges do not end in rows.
        uint col = uint((column + x + 2 * around) % around);
        float up = q.y + h01(col * 747796405u ^ seed);
        int row = int(floor(up));
        for (int y = -1; y <= 1; ++y)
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
        for (int k = 1; k <= 6; ++k)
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
        for (int k = 1; k <= 3; ++k)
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
}
namespace now {
#include "bark.inc"
}

const float PI = 3.14159265, PX = .001069; // radians per pixel: 1080 rows, 60 degrees
float lum(float3 c) { return .2126 * c.x + .7152 * c.y + .0722 * c.z; }

// Colour of the pixel at (x, y) from the trunk's axis at eye height, `away` m from its surface; false: past the
// trunk. The terms of bark_fs (broadleaf.slang) for furrowed bark in full leaf, without the crown and the gloss.
bool shade(bool fresh_code, float radius, float away, int x, int y, float3 sun, float3 &out)
{
    float3 eye(-away - radius, 0, 1.5);
    auto ray = [&](float px, float py) { return float3(1, -(px + .5) * PX, -(py + .5) * PX); };
    float3 d = ray(x, y);
    float a = d.x * d.x + d.y * d.y, b = eye.x * d.x, c = eye.x * eye.x - radius * radius, disc = b * b - a * c;
    if (disc <= 0) return false;
    float3 p = eye + d * ((-b - sqrtf(disc)) / a);
    float3 n(p.x / radius, p.y / radius, 0), tangent(-n.y, n.x, 0);
    auto step = [&](float3 r) { return eye + r * (dot(p - eye, n) / dot(r, n)) - p; };
    float3 dx = step(ray(x + 1, y)), dy = step(ray(x, y + 1));
    float fp = max(length(dx), length(dy)), turn = 1 / (2 * PI * radius);
    float u = atan2f(p.y, p.x) / (2 * PI);
    float2 uv(u < 0 ? u + 1 : u, p.z), ux(dot(dx, tangent) * turn, dx.z), uy(dot(dy, tangent) * turn, dy.z);
    float2 plates(38, 1.9), filter = abs(ux) + abs(uy), warp;
    float span = max(filter.x * 38, filter.y * 1.9), grain = 0;
    uint seed = 12345;
    float weather = wood_noise(p * float3(4.8, 4.8, 2.5), seed) * (1 - smoothstep(.16, .55, fp));
    if (span < 1.2)
    {
        float fx = fresh_code ? 1 - smoothstep(.25, .4, span) : 1, fy = fresh_code ? 1 - smoothstep(.007, .012, fp) : 1;
        float fibre = fx > 0 || fp < .021 ? wood_noise(p * float3(61, 61, 17), seed + 3u) : 0;
        float fleck = fy > 0 ? wood_noise(p * float3(182, 182, 60), seed + 17u) : 0;
        warp = float2(weather * .53 + .10 * fibre * fx, .13 * fibre * fx) + .046 * fleck * fy;
        grain = fibre * (1 - smoothstep(.006, .021, fp)) + fleck * (1 - smoothstep(.002, .009, fp));
        if (fp < .004) grain += .75 * wood_noise(p * float3(670, 670, 230), seed + 29u) * (1 - smoothstep(.001, .004, fp));
    }
    float old = smoothstep(.05, .26, radius) * lerp(1, .55, smoothstep(2.5, 9, p.z + weather));
    float shown = 1 - smoothstep(.35, 1.2, span), strength = lerp(.35, 1, old), lit = 1, open = 1;
    float3 ridges(.92);
    if (shown > 0)
    {
        float3 a1 = cross(dy, n), ay = cross(n, dx);
        float over = 1 / dot(dx, a1);
        float3 gx = (ux.x * a1 + uy.x * ay) * 38 * over, gy = (ux.y * a1 + uy.y * ay) * 1.9 * over, view = normalize(eye - p);
        float deep = old * min(.085 * radius, .04) * (1 + .3 * expf(-1.2 * p.z)), near = 1 - smoothstep(.006, .014, fp);
        float h, id, crack;
        auto take = [&](auto w) { h = w.r.h; id = w.r.id; crack = w.r.crack; n = w.n; lit = lerp(1, w.lit, shown); open = lerp(1, w.open, shown * strength); };
        if (fresh_code) take(now::bark_furrows(uv * plates + warp, gx, gy, n, view, sun, deep * shown, near, filter * plates, seed));
        else take(plain::bark_furrows(uv * plates + warp, gx, gy, n, view, sun, deep * shown, near, filter * plates, 38, seed));
        float fresh = frac(id * 37);
        float3 crown = lerp(float3(1.34, 1.27, 1.20), float3(1.76, 1.64, 1.56), frac(id * 11));
        if (fresh > .97 - .10 * smoothstep(-.1, .7, weather)) crown = lerp(float3(1.95, 1.62, 1.44), float3(1.70, 1.18, .92), frac(id * 91));
        float3 cut = lerp(float3(.58, .49, .44), crown, smoothstep(.2, .8, h)) * (1 - .45 * crack);
        ridges = lerp(float3(.92), cut, shown * strength * (1 - .45 * smoothstep(.004, .02, fp)));
    }
    float3 alb = ridges * (1 + weather * float3(.16, .20, .24)) * (1 + .34 * grain);
    out = alb * (3 * saturate(dot(n, sun)) * lit + .7 * (.6 + .4 * n.z) * open);
    return true;
}

int main()
{
    // The search itself: mean and largest difference of the height, hashes.
    const int points = 300000;
    double mean = 0, most = 0;
    HASHES = 0;
    long plain_hashes = 0;
    for (int i = 0; i < points; i++)
    {
        float2 q(drand48() * 44 - 3, drand48() * 40);
        uint seed = lrand48();
        long before = HASHES;
        float a = plain::bark_ridge(q, 38, seed).h;
        plain_hashes += HASHES - before;
        double d = fabsf(a - now::ridge_at(now::bark_cells(q, seed), q).h);
        mean += d / points;
        most = std::max(most, d);
    }
    printf("search %g %g %g %g\n", mean, most, double(plain_hashes) / points, double(HASHES - plain_hashes) / points);
    // Whole trunks: radius, distance, then before and after: hashes, distances and noise hashes per pixel, mean,
    // spread and step from pixel to pixel of the brightness; last the mean and largest change of a pixel.
    float3 suns[3] = {normalize(float3(-.55, .6, .62)), normalize(float3(-.2, -.95, .25)), normalize(float3(-.9, .1, .45))};
    for (float radius : {.3f, .12f})
        for (float away : {.3f, .6f, 1.2f, 2.5f, 5.f, 8.f, 12.f, 16.f, 24.f, 40.f})
        {
            // The two nearest look up along the stem from its foot, at 85 to 88 degrees.
            bool up = away < 1;
            int w = min(320, radius / (away * PX) + 2), h = min(160, 1.4 / (away * PX));
            std::vector<float> v[2];
            double r[2][6] = {}, change = 0, worst = 0;
            for (int m = 0; m < 2; m++)
            {
                HASHES = DISTS = NH = 0;
                long n = 0, steps = 0;
                for (float3 sun : suns)
                    for (int y = -h; y < h; y++)
                    {
                        float last = -1;
                        for (int x = -w; x < w; x++)
                        {
                            float3 c;
                            if (!shade(m, radius, away, x, up ? 60 * y - 21000 : y, sun, c)) { last = -1; continue; }
                            float l = lum(c);
                            v[m].push_back(l);
                            r[m][3] += l;
                            r[m][4] += l * l;
                            if (last >= 0) { r[m][5] += fabsf(l - last); steps++; }
                            last = l;
                            n++;
                        }
                    }
                r[m][0] = double(HASHES) / n;
                r[m][1] = double(DISTS) / n;
                r[m][2] = double(NH) / n;
                r[m][3] /= n;
                r[m][4] = sqrt(r[m][4] / n - r[m][3] * r[m][3]);
                r[m][5] /= steps;
            }
            for (size_t i = 0; i < v[0].size(); i++)
            {
                double d = fabsf(v[0][i] - v[1][i]) / r[0][3];
                change += d / v[0].size();
                worst = std::max(worst, d);
            }
            printf("trunk %g %g", radius, away);
            for (int k = 0; k < 6; k++) printf(" %.4g %.4g", r[0][k], r[1][k]);
            printf(" %.4f %.3f\n", change, worst);
        }
}
