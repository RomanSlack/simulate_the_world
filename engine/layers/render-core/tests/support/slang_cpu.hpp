// Enough of Slang's vectors, textures and intrinsics to compile a shader's own text as C++, so a
// CPU test runs the code the GPU runs. Not modelled: f16 storage, barriers, derivatives.
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <type_traits>
#include <vector>

#define groupshared static
#define GroupMemoryBarrierWithGroupSync()

namespace slang {
using uint = uint32_t;

// A swizzle: elements I... of the N-element vector it shares storage with.
template <class V, class T, int N, int... I> struct Sw {
    T d[N];
    V get() const { return V(d[I]...); }
    operator V() const { return get(); }
    Sw& operator=(const V& o) { int k = 0; ((d[I] = o.v[k++]), ...); return *this; }
    Sw& operator+=(const V& o) { int k = 0; ((d[I] += o.v[k++]), ...); return *this; }
    Sw& operator*=(const V& o) { int k = 0; ((d[I] *= o.v[k++]), ...); return *this; }
    Sw& operator/=(const V& o) { int k = 0; ((d[I] /= o.v[k++]), ...); return *this; }
};
template <class V, class T, int N, int... I> V plain(const Sw<V, T, N, I...>& s) { return s.get(); }
template <class V> requires requires { V::N; } const V& plain(const V& v) { return v; }
template <class A, int K> concept Vec = requires(A a) { requires std::remove_cvref_t<decltype(plain(a))>::N == K; };

#define ASSIGN(V)                                                                  \
    V& operator+=(const V& o) { for (int i = 0; i < N; i++) v[i] += o.v[i]; return *this; } \
    V& operator-=(const V& o) { for (int i = 0; i < N; i++) v[i] -= o.v[i]; return *this; } \
    V& operator*=(const V& o) { for (int i = 0; i < N; i++) v[i] *= o.v[i]; return *this; } \
    V& operator/=(const V& o) { for (int i = 0; i < N; i++) v[i] /= o.v[i]; return *this; }

template <class T> struct V2 {
    static constexpr int N = 2;
    union { T v[2]; struct { T x, y; }; struct { T r, g; }; Sw<V2, T, 2, 0, 1> xy; };
    V2() : v{} {}
    V2(T a) : v{a, a} {}
    V2(T a, T b) : v{a, b} {}
    template <Vec<2> A> explicit V2(const A& a) : v{T(plain(a).v[0]), T(plain(a).v[1])} {}
    ASSIGN(V2)
};
template <class T> struct V3 {
    static constexpr int N = 3;
    union { T v[3]; struct { T x, y, z; }; struct { T r, g, b; }; Sw<V3, T, 3, 0, 1, 2> xyz, rgb; Sw<V2<T>, T, 3, 0, 1> xy; };
    V3() : v{} {}
    V3(T a) : v{a, a, a} {}
    V3(T a, T b, T c) : v{a, b, c} {}
    template <Vec<2> A> V3(const A& a, T c) : v{T(plain(a).v[0]), T(plain(a).v[1]), c} {}
    template <Vec<3> A> explicit V3(const A& a) : v{T(plain(a).v[0]), T(plain(a).v[1]), T(plain(a).v[2])} {}
    ASSIGN(V3)
};
template <class T> struct V4 {
    static constexpr int N = 4;
    union {
        T v[4];
        struct { T x, y, z, w; };
        struct { T r, g, b, a; };
        Sw<V3<T>, T, 4, 0, 1, 2> xyz, rgb;
        Sw<V2<T>, T, 4, 0, 1> xy;
        Sw<V2<T>, T, 4, 2, 3> zw;
    };
    V4() : v{} {}
    V4(T s) : v{s, s, s, s} {}
    V4(T a, T b, T c, T d) : v{a, b, c, d} {}
    template <Vec<3> A> V4(const A& a, T d) : v{T(plain(a).v[0]), T(plain(a).v[1]), T(plain(a).v[2]), d} {}
    template <Vec<2> A> V4(const A& a, T c, T d) : v{T(plain(a).v[0]), T(plain(a).v[1]), c, d} {}
    ASSIGN(V4)
};
using float2 = V2<float>; using float3 = V3<float>; using float4 = V4<float>;
using int2 = V2<int>;     using int3 = V3<int>;     using int4 = V4<int>;
using uint2 = V2<uint>;   using uint3 = V3<uint>;   using uint4 = V4<uint>;

struct Mask { bool v[4]; int n; };
inline bool any(Mask m) { bool r = false; for (int i = 0; i < m.n; i++) r |= m.v[i]; return r; }
inline bool all(Mask m) { bool r = true; for (int i = 0; i < m.n; i++) r &= m.v[i]; return r; }

// Free functions per type (not templates), so that swizzles and scalars convert.
#define BIN(V, T, op)                                                                                       \
    inline V operator op(const V& a, const V& b) { V r; for (int i = 0; i < V::N; i++) r.v[i] = a.v[i] op b.v[i]; return r; } \
    inline V operator op(const V& a, T b) { return a op V(b); }                                             \
    inline V operator op(T a, const V& b) { return V(a) op b; }
#define CMP(V, T, op)                                                                                       \
    inline Mask operator op(const V& a, const V& b) { Mask r{{}, V::N}; for (int i = 0; i < V::N; i++) r.v[i] = a.v[i] op b.v[i]; return r; } \
    inline Mask operator op(const V& a, T b) { return a op V(b); }
#define FN2(V, name) inline V name(const V& a, const V& b) { V r; for (int i = 0; i < V::N; i++) r.v[i] = name(a.v[i], b.v[i]); return r; }
#define FN1(V, name) inline V name(const V& a) { V r; for (int i = 0; i < V::N; i++) r.v[i] = name(a.v[i]); return r; }
#define NUM(T)                                                      \
    inline T min(T a, T b) { return b < a ? b : a; }                \
    inline T max(T a, T b) { return a < b ? b : a; }                \
    inline T clamp(T x, T lo, T hi) { return min(max(x, lo), hi); }
NUM(float) NUM(int) NUM(uint)
#define F1(name) inline float name(float x) { return ::name##f(x); }
F1(exp) F1(exp2) F1(log) F1(log2) F1(sqrt) F1(floor) F1(sin) F1(cos) F1(asin) F1(acos)
inline float round(float x) { return ::nearbyintf(x); }
inline float abs(float x) { return ::fabsf(x); }
inline int abs(int x) { return x < 0 ? -x : x; }
inline float ceil(float x) { return ::ceilf(x); }
inline float pow(float a, float b) { return ::powf(a, b); }
inline float rsqrt(float x) { return 1.0f / ::sqrtf(x); }
inline float saturate(float x) { return min(max(x, 0.0f), 1.0f); }
inline float degrees(float x) { return x * 57.29577951f; }
inline float lerp(float a, float b, float t) { return a + (b - a) * t; }
inline float smoothstep(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3.0f - 2.0f * t); }

#define VEC(V, T)                                                                                    \
    BIN(V, T, +) BIN(V, T, -) BIN(V, T, *) BIN(V, T, /) CMP(V, T, <) CMP(V, T, >) CMP(V, T, >=) CMP(V, T, <=) CMP(V, T, !=) CMP(V, T, ==) \
    FN2(V, min) FN2(V, max) inline V operator-(const V& a) { return V(T(0)) - a; }                   \
    inline V clamp(const V& x, const V& lo, const V& hi) { return min(max(x, lo), hi); }
VEC(float2, float) VEC(float3, float) VEC(float4, float) VEC(int2, int) VEC(int3, int) VEC(uint2, uint) VEC(uint3, uint)
#define FVEC(V)                                                                                      \
    FN1(V, exp) FN1(V, log2) FN1(V, sqrt) FN1(V, floor) FN1(V, round) FN1(V, abs) FN1(V, saturate) FN2(V, pow) \
    inline float dot(const V& a, const V& b) { float s = 0; for (int i = 0; i < V::N; i++) s += a.v[i] * b.v[i]; return s; } \
    inline float length(const V& a) { return sqrt(dot(a, a)); }                                      \
    inline V normalize(const V& a) { return a * rsqrt(dot(a, a)); }                                  \
    inline V lerp(const V& a, const V& b, float t) { return a + (b - a) * t; }                       \
    inline Mask isnan(const V& a) { Mask r{{}, V::N}; for (int i = 0; i < V::N; i++) r.v[i] = a.v[i] != a.v[i]; return r; }
FVEC(float2) FVEC(float3) FVEC(float4)

struct float3x3 {
    float3 r[3];
    float3x3() {}
    float3x3(const float3& a, const float3& b, const float3& c) : r{a, b, c} {}
    const float3& operator[](int i) const { return r[i]; }
};
inline float3x3 operator+(const float3x3& a, const float3x3& b) { return float3x3(a[0] + b[0], a[1] + b[1], a[2] + b[2]); }
inline float3x3 operator*(float s, const float3x3& a) { return float3x3(s * a[0], s * a[1], s * a[2]); }

// Columns, as the Rust side writes them.
struct float4x4 { float4 c[4]; };
inline float4 mul(const float4x4& m, const float4& v) { return m.c[0] * v.x + m.c[1] * v.y + m.c[2] * v.z + m.c[3] * v.w; }

template <class T> using ConstantBuffer = T;
struct SamplerState {};
template <class T> struct Texture2D {
    int w = 0, h = 0;
    std::vector<T> px;
    void size(int a, int b) { w = a; h = b; px.assign(size_t(a) * b, T()); }
    T Load(const int3& p) const { return p.x < 0 || p.y < 0 || p.x >= w || p.y >= h ? T() : px[size_t(p.y) * w + p.x]; }
    // Bilinear, clamped to the edge.
    T SampleLevel(const SamplerState&, const float2& uv, float) const {
        float x = uv.x * w - 0.5f, y = uv.y * h - 0.5f, fx = floor(x), fy = floor(y);
        auto at = [&](int i, int j) { return px[size_t(clamp(int(fy) + j, 0, h - 1)) * w + clamp(int(fx) + i, 0, w - 1)]; };
        T a = at(0, 0) + (at(1, 0) - at(0, 0)) * (x - fx), b = at(0, 1) + (at(1, 1) - at(0, 1)) * (x - fx);
        return a + (b - a) * (y - fy);
    }
};
template <class T> struct WTexture2D : Texture2D<T> {
    void Store(const uint2& p, const T& v) { this->px[size_t(p.y) * this->w + p.x] = v; }
};
template <class T> struct RWStructuredBuffer {
    std::vector<T> v;
    T& operator[](size_t i) { return v[i]; }
};
inline void InterlockedAdd(uint& a, uint b) { a += b; }

// Test side: little-endian words in on stdin, out on stdout.
template <class T> void get(T* p, size_t n) { if (fread(p, sizeof(T), n, stdin) != n) exit(3); }
template <class T> void put(const T* p, size_t n) { fwrite(p, sizeof(T), n, stdout); }
