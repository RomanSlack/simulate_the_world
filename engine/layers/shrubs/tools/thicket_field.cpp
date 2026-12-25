// Which planet-fixed pattern should say where a thicket ends? The same 2 m crowns are placed by each
// candidate on a 25 degree slope cut through the 3D lattices, at a given canopy share, and measured as
// docs/research/cover-pattern.md measures the photographs (1 m mask, 3 x 3 majority, 4-connected). The far
// form of each candidate is held against the box mean of its own crowns at 2 to 16 m a pixel.
// Statistics of the rules, not the shader: own hashes.  g++ -O2 -o tf tools/thicket_field.cpp && ./tf [part of a name]
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>
struct V { double x, y, z; };
static V operator+(V a, V b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static V operator-(V a, V b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static V operator*(V a, double s) { return {a.x * s, a.y * s, a.z * s}; }
static double dot(V a, V b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static double len(V a) { return std::sqrt(dot(a, a)); }
struct H4 { double v[4]; };
static H4 h(int64_t x, int64_t y, int64_t z, uint64_t s)
{
    uint64_t k = uint64_t(x) * 73856093u ^ uint64_t(y) * 19349663u ^ uint64_t(z) * 83492791u ^ s * 2654435761u;
    H4 o;
    for (double& v : o.v) {
        k += 0x9E3779B97F4A7C15ull;
        uint64_t q = k;
        q = (q ^ (q >> 30)) * 0xBF58476D1CE4E5B9ull;
        q = (q ^ (q >> 27)) * 0x94D049BB133111EBull;
        v = double((q ^ (q >> 31)) >> 11) / 9007199254740992.0;
    }
    return o;
}
static double cdf(double z) { return 0.5 * (std::tanh(0.851 * z) + 1); }
static double inv(double p) { return std::atanh(std::clamp(2 * p - 1, -0.9999, 0.9999)) / 0.851; }
static double sat(double x) { return std::clamp(x, 0.0, 1.0); }
static double step(double a, double b, double x) { double t = sat((x - a) / (b - a)); return t * t * (3 - 2 * t); }
static double gn(V p, double lam, uint64_t s)
{
    V q = p * (1 / lam);
    double c[3] = {std::floor(q.x), std::floor(q.y), std::floor(q.z)}, f[3] = {q.x - c[0], q.y - c[1], q.z - c[2]}, r = 0;
    for (int k = 0; k < 8; k++) {
        int o[3] = {k & 1, k >> 1 & 1, k >> 2};
        H4 g = h(int64_t(c[0]) + o[0], int64_t(c[1]) + o[1], int64_t(c[2]) + o[2], s);
        V d = {g.v[0] * 2 - 1, g.v[1] * 2 - 1, g.v[2] * 2 - 1};
        double w = 1, e = 0, n = len(d) + 1e-9, dd[3] = {d.x, d.y, d.z};
        for (int i = 0; i < 3; i++) {
            double u = f[i] * f[i] * f[i] * (f[i] * (f[i] * 6 - 15) + 10);
            w *= o[i] ? u : 1 - u;
            e += dd[i] / n * (f[i] - o[i]);
        }
        r += w * e;
    }
    return r / 0.27; // about unit SD
}
static const int N = 512;
static const double CIN = 0.92, T = 25 * M_PI / 180;
static V at(double x, double y) { return V{5123, -811, 9377} + V{0.8, 0.6, 0} * x + V{-0.6 * std::cos(T), 0.8 * std::cos(T), std::sin(T)} * y; }

struct Rule {
    const char* name;
    int kind;        // 0 noise, 1 clones shrinking (shrubs-b2), 2 clones growing together under coarse noise
    double exp, edge; // noise: amplitude exponent, edge half width; kind 2: edge half width (m)
    double L, a2;    // clone cell (m), variance share of the coarse noise
    // membership probability of the ground at p; foot: metres a pixel; zt threshold; G growth (kind 1)
    double prob(V p, double foot, double zt, double G) const
    {
        if (kind == 0) {
            double z = 0, a = 0, k2 = 0;
            for (int o = 1; o <= 6; o++) {
                double lam = 1 << o, w = std::pow(lam, exp), k = sat((lam / foot - 2) * 0.5);
                a += w * w, k2 += w * w * k * k;
                if (k > 0) z += w * k * gn(p, lam, 7 + o);
            }
            k2 /= a;
            return cdf((z / std::sqrt(a) - zt) / std::sqrt(1 - k2 + edge * edge * k2));
        }
        double hold = cdf(-zt), y = 0, k2 = 0;
        if (kind == 2) {
            for (int o = 5; o <= 6; o++) {
                double lam = 1 << o, k = sat((lam / foot - 2) * 0.5);
                k2 += 0.5 * k * k;
                if (k > 0) y += std::sqrt(0.5) * k * gn(p, lam, 7 + o);
            }
            hold = cdf((std::sqrt(a2) * y - zt) / std::sqrt(1 - a2 * k2));
        }
        int64_t c[3] = {int64_t(std::floor(p.x / L)), int64_t(std::floor(p.y / L)), int64_t(std::floor(p.z / L))};
        double d1 = 1e9, d2 = 1e9, sh = 0, A = 1e9, D = 1e9;
        for (int k = 0; k < 27; k++) {
            int64_t o[3] = {c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1};
            H4 a = h(o[0], o[1], o[2], 11), g = h(o[0], o[1], o[2], 12);
            double d = len(V{(o[0] + a.v[0]) * L, (o[1] + a.v[1]) * L, (o[2] + a.v[2]) * L} - p) - 0.21 * L * a.v[3];
            if (d < d1) { d2 = d1; d1 = d; sh = 0.1 + 0.8 * g.v[1] + 20 * std::max(g.v[0] - G, 0.0); }
            else if (d < d2) d2 = d;
            double v = std::clamp(REACH * edge * 12.0 * (hold - g.v[0]), -REACH * edge, REACH * edge);
            A = std::min(A, d - v), D = std::min(D, d + v);
        }
        double far = sat(((kind == 1 ? 1 : 2) * L / foot - 1) * 0.5);
        if (kind == 1) {
            double m = 0.5 * (d2 - d1) - sh, w = 1.8 + 0.5 * foot;
            return foot < 0.1 ? m > 0 : hold + (step(-w, w, m) - hold) * far;
        }
        far *= edge / std::sqrt(edge * edge + 0.0625 * foot * foot);
        double x = 0.5 * (D - A) / edge;
        return cdf(inv(hold) + (x - inv(hold)) * far);
    }
    static constexpr double REACH = 2.5;
};

static std::vector<double> sizes(const std::vector<char>& b, char want)
{
    std::vector<char> seen(b.size());
    std::vector<int> st;
    std::vector<double> a;
    for (int s = 0; s < N * N; s++) {
        if (seen[s] || b[s] != want) continue;
        double n = 0;
        st.push_back(s), seen[s] = 1;
        while (!st.empty()) {
            int q = st.back(); st.pop_back(); n++;
            int x = q % N, y = q / N, t[4] = {x ? q - 1 : -1, x + 1 < N ? q + 1 : -1, y ? q - N : -1, y + 1 < N ? q + N : -1};
            for (int k : t) if (k >= 0 && !seen[k] && b[k] == want) seen[k] = 1, st.push_back(k);
        }
        if (n >= 4) a.push_back(n);
    }
    std::sort(a.begin(), a.end());
    double t = 0, c = 0, r[2] = {0, 0};
    for (double v : a) t += v;
    for (double v : a) { c += v; if (!r[0] && c >= 0.5 * t) r[0] = v; if (!r[1] && c >= 0.9 * t) r[1] = v; }
    return {r[0], r[1]};
}

int main(int n, char** a)
{
    std::vector<Rule> rules = {{"noise, now (0, 0.35)", 0, 0.0, 0.35, 0, 0}, {"noise, grain (0.2, 0.15)", 0, 0.2, 0.15, 0, 0}, {"b2: 24 m clones", 1, 0, 0, 24, 0}};
    for (double L : {12.0, 16.0}) for (double a : {0.0, 0.35, 0.6}) for (double e : {1.6}) {
        static char nm[64][40]; static int k = 0;
        snprintf(nm[k], 40, "clones %.0f m a2 %.2f e %.1f", L, a, e);
        rules.push_back({nm[k++], 2, 0, e, L, a});
    }
    static const double G[9] = {-0.62, -0.32, -0.14, 0.02, 0.17, 0.33, 0.50, 0.70, 1.0};
    printf("rule | share asked | drawn | patches m2 50/90%% by area | openings | variance at 1 to 32 m | far form: correlation, rms, mean ratio at 2, 4, 8, 16 m a pixel\n");
    for (const Rule& r : rules) if (n < 2 || strstr(r.name, a[1])) for (double s : {0.3, 0.5, 0.7, 0.85}) {
        double occ = s / CIN, zt = inv(1 - occ), f = occ * 8, g = G[int(f)] + (G[int(f) + 1] - G[int(f)]) * (f - int(f));
        std::vector<char> m(4 * N * N);
        for (int i = 0; i < N / 2; i++) for (int j = 0; j < N / 2; j++) {
            H4 a = h(i, j, 0, 3), e = h(i, j, 0, 4);
            double x = 2 * (i + a.v[0]), y = 2 * (j + a.v[1]);
            double fr = r.kind == 1 ? 3.6 : 0; // b2's crowns read the margin at a jittered place
            double p = r.prob(at(x + (a.v[2] - 0.5) * fr, y + (a.v[3] - 0.5) * fr), 0.02, zt, g);
            if (e.v[0] >= p) continue;
            double R = 1.55 * std::sqrt(0.45 + 0.55 * step(0.3, 0.9, p));
            for (int u = std::max(0, int(2 * (x - R))); u <= std::min(2 * N - 1, int(2 * (x + R))); u++)
                for (int v = std::max(0, int(2 * (y - R))); v <= std::min(2 * N - 1, int(2 * (y + R))); v++)
                    if (std::hypot((u + 0.5) / 2 - x, (v + 0.5) / 2 - y) < R) m[u * 2 * N + v] = 1;
        }
        auto box = [&](int k) {
            std::vector<double> o((N / k) * (N / k));
            for (int u = 0; u < 2 * N; u++) for (int v = 0; v < 2 * N; v++) o[u / (2 * k) * (N / k) + v / (2 * k)] += m[u * 2 * N + v] / (4.0 * k * k);
            return o;
        };
        auto one = box(1);
        std::vector<char> b(N * N);
        for (int u = 0; u < N; u++) for (int v = 0; v < N; v++) {
            int n = 0, t = 0;
            for (int x = std::max(u - 1, 0); x <= std::min(u + 1, N - 1); x++) for (int y = std::max(v - 1, 0); y <= std::min(v + 1, N - 1); y++) t++, n += one[x * N + y] > 0.5;
            b[u * N + v] = 2 * n > t;
        }
        auto var = [](const auto& q) { double a = 0, c = 0; for (double v : q) a += v, c += v * v; a /= q.size(); return c / q.size() - a * a; };
        double mean = 0;
        for (double v : one) mean += v / one.size();
        auto pa = sizes(b, 1), op = sizes(b, 0);
        printf("%-26s | %.2f | %.2f | %6.0f %6.0f | %6.0f %6.0f | %.3f |", r.name, s, mean, pa[0], pa[1], op[0], op[1], var(b) - var(box(32)));
        for (int k : {2, 4, 8, 16}) {
            auto t = box(k);
            double st = 0, sy = 0, tt = 0, yy = 0, ty = 0, n = t.size();
            for (int u = 0; u < N / k; u++) for (int v = 0; v < N / k; v++) {
                double y = CIN * r.prob(at((u + 0.5) * k, (v + 0.5) * k), k, zt, g), q = t[u * (N / k) + v];
                st += q, sy += y, tt += q * q, yy += y * y, ty += q * y;
            }
            double cov = ty / n - st * sy / n / n, vt = tt / n - st * st / n / n, vy = yy / n - sy * sy / n / n;
            printf(" %.2f %.2f %.2f;", cov / std::sqrt(vt * vy + 1e-12), std::sqrt(tt / n + yy / n - 2 * ty / n), sy / st);
        }
        printf("\n"), fflush(stdout);
    }
}
