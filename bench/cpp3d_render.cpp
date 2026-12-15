// Caventus render benchmark — deterministic software 3D renderer.
//
// Reproduces the shape of a "cpp-3d-styles" style render: N frames of
// 1024x576, ray-traced scene with two light bounces, animated camera,
// fixed work per frame (no randomness, no I/O in the hot loop).
//
// Usage:
//   cpp3d_render --frames 48 --width 1024 --height 576
//   cpp3d_render --chunk 0 8            # frames [0,8) only  (one worker)
//   cpp3d_render --chunk 8 8 --threads 2
//   cpp3d_render --json
//
// Output (one line, machine readable):
//   {"frames":8,"start":0,"width":1024,"height":576,"threads":1,"sec":0.000,"checksum":123}
//
// Build (on device, inside the Droidspaces container):
//   clang++ -O2 -std=c++17 -o /var/tmp/caventus-render/cpp3d_render bench/cpp3d_render.cpp
//
// Deterministic: same frames/args always produce the same checksum, so a
// faster run is a real win and a broken run is visible immediately.
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <chrono>
#include <thread>
#include <vector>
#include <string>
#include <sys/resource.h>

struct Vec3 {
    double x, y, z;
    Vec3() : x(0), y(0), z(0) {}
    Vec3(double a, double b, double c) : x(a), y(b), z(c) {}
    Vec3 operator+(const Vec3& o) const { return {x + o.x, y + o.y, z + o.z}; }
    Vec3 operator-(const Vec3& o) const { return {x - o.x, y - o.y, z - o.z}; }
    Vec3 operator*(double s) const { return {x * s, y * s, z * s}; }
    Vec3 operator*(const Vec3& o) const { return {x * o.x, y * o.y, z * o.z}; }
    double dot(const Vec3& o) const { return x * o.x + y * o.y + z * o.z; }
    Vec3 norm() const {
        double l = std::sqrt(dot(*this));
        return l > 1e-12 ? (*this) * (1.0 / l) : Vec3();
    }
};

struct Sphere {
    Vec3 c;
    double r;
    Vec3 albedo;
    double spec;
};

static const int SPHERE_GRID = 5;
static const int SPHERE_COUNT = SPHERE_GRID * SPHERE_GRID + 3;
static Sphere g_spheres[SPHERE_COUNT];
static Vec3 g_light1, g_light2;

static void init_scene() {
    int n = 0;
    for (int i = 0; i < SPHERE_GRID; i++) {
        for (int j = 0; j < SPHERE_GRID; j++) {
            double x = (i - 2) * 1.7;
            double z = (j - 2) * 1.7 - 3.0;
            double y = 0.55 + 0.18 * ((i * 3 + j * 5) % 3);
            double hue = (i * SPHERE_GRID + j) / (double)SPHERE_COUNT;
            g_spheres[n++] = {{x, y, z}, 0.55,
                              {0.25 + 0.7 * hue, 0.35 + 0.5 * (1.0 - hue), 0.55 + 0.4 * hue},
                              0.25};
        }
    }
    g_spheres[n++] = {{-3.4, 1.1, -7.0}, 1.1, {0.90, 0.55, 0.30}, 0.55};
    g_spheres[n++] = {{3.6, 0.9, -6.2}, 0.9, {0.35, 0.75, 0.85}, 0.40};
    g_spheres[n++] = {{0.0, 0.35, -1.6}, 0.35, {0.95, 0.92, 0.85}, 0.65};
    g_light1 = Vec3(-4.0, 6.5, 1.5).norm();
    g_light2 = Vec3(3.5, 4.0, -2.0).norm();
}

// Returns hit distance (0 = miss), fills normal + albedo.
static double trace(const Vec3& ro, const Vec3& rd, Vec3* nrm, Vec3* alb, double* spec) {
    double best = 0.0;
    int best_i = -1;
    for (int i = 0; i < SPHERE_COUNT; i++) {
        Vec3 oc = ro - g_spheres[i].c;
        double b = oc.dot(rd);
        double c = oc.dot(oc) - g_spheres[i].r * g_spheres[i].r;
        double disc = b * b - c;
        if (disc <= 0) continue;
        double sq = std::sqrt(disc);
        double t = -b - sq;
        if (t <= 1e-4) t = -b + sq;
        if (t <= 1e-4) continue;
        if (best_i < 0 || t < best) {
            best = t;
            best_i = i;
        }
    }
    // ground plane y = 0 (checker)
    if (rd.y < -1e-9) {
        double t = -ro.y / rd.y;
        if (t > 1e-4 && (best_i < 0 || t < best)) {
            Vec3 p = ro + rd * t;
            int chk = ((int)std::floor(p.x) + (int)std::floor(p.z)) & 1;
            *nrm = Vec3(0, 1, 0);
            *alb = chk ? Vec3(0.22, 0.24, 0.27) : Vec3(0.62, 0.64, 0.68);
            *spec = 0.06;
            return t;
        }
    }
    if (best_i < 0) return 0.0;
    Vec3 p = ro + rd * best;
    *nrm = (p - g_spheres[best_i].c).norm();
    *alb = g_spheres[best_i].albedo;
    *spec = g_spheres[best_i].spec;
    return best;
}

static Vec3 shade(const Vec3& ro, const Vec3& rd, int bounce) {
    Vec3 nrm, alb;
    double spec = 0.0;
    double t = trace(ro, rd, &nrm, &alb, &spec);
    if (t <= 0.0) {
        // sky gradient
        double k = 0.5 * (rd.y + 1.0);
        return Vec3(0.06, 0.08, 0.12) * (1.0 - k) + Vec3(0.45, 0.58, 0.75) * k;
    }
    Vec3 p = ro + rd * t;
    Vec3 col;
    for (int li = 0; li < 2; li++) {
        const Vec3& L = li == 0 ? g_light1 : g_light2;
        double ndl = nrm.dot(L);
        if (ndl <= 0.0) continue;
        Vec3 sh_org = p + nrm * 1e-3;
        Vec3 sn, sa;
        double ss;
        double occ = trace(sh_org, L, &sn, &sa, &ss);
        double shadow = occ > 0.0 ? 0.15 : 1.0;
        double w = li == 0 ? 1.0 : 0.45;
        col = col + alb * (ndl * shadow * w);
        Vec3 h = (L - rd).norm();
        double ndh = nrm.dot(h);
        if (ndh > 0.0) {
            double s = std::pow(ndh, 48.0) * spec * shadow * w;
            col = col + Vec3(s, s, s);
        }
    }
    // ambient bounce
    if (bounce < 2) {
        Vec3 r = (rd - nrm * (2.0 * rd.dot(nrm))).norm();
        Vec3 refl = shade(p + nrm * 1e-3, r, bounce + 1);
        col = col * 0.82 + refl * (0.12 + spec * 0.45);
    }
    return col;
}

struct FrameOut {
    uint64_t checksum;
    double ms;
};

static FrameOut render_frame(int f, int w, int h, int total, int aa) {
    double ang = 0.35 + 0.55 * (f / (double)(total > 1 ? total : 1));
    Vec3 cam(std::sin(ang) * 1.2, 2.05, 3.6 + std::cos(ang) * 0.6);
    Vec3 target(0.0, 0.55, -3.2);
    Vec3 fwd = (target - cam).norm();
    Vec3 right = Vec3(0, 1, 0).dot(fwd) == 0 ? Vec3(1, 0, 0) : Vec3(0, 1, 0) - fwd * Vec3(0, 1, 0).dot(fwd);
    right = right.norm();
    Vec3 up = Vec3(right.y * fwd.z - right.z * fwd.y, right.z * fwd.x - right.x * fwd.z,
                   right.x * fwd.y - right.y * fwd.x);
    const double fov = 0.95;
    const double aspect = w / (double)h;

    uint64_t sum = 1469598103934665603ULL;
    double acc = 0.0;
    auto t0 = std::chrono::steady_clock::now();
    const int taps = aa * aa;
    const double inv_taps = 1.0 / taps;
    for (int y = 0; y < h; y++) {
        for (int x = 0; x < w; x++) {
            double l = 0.0;
            for (int ty = 0; ty < aa; ty++) {
                double sy = (1.0 - 2.0 * ((double)y + (ty + 0.5) / aa) / h) * fov;
                for (int tx = 0; tx < aa; tx++) {
                    double sx = (2.0 * ((double)x + (tx + 0.5) / aa) / w - 1.0) * fov * aspect;
                    Vec3 rd = (fwd + right * sx + up * sy).norm();
                    Vec3 c = shade(cam, rd, 0);
                    l += (c.x * 0.299 + c.y * 0.587 + c.z * 0.114) * inv_taps;
                }
            }
            int q = (int)(l * 4095.0);
            if (q < 0) q = 0;
            if (q > 4095) q = 4095;
            sum ^= (uint64_t)q;
            sum *= 1099511628211ULL;
            acc += l;
        }
    }
    auto t1 = std::chrono::steady_clock::now();
    double ms = std::chrono::duration<double, std::milli>(t1 - t0).count();
    sum ^= (uint64_t)(acc * 1000.0);
    return {sum, ms};
}

int main(int argc, char** argv) {
    int frames = 48, width = 1024, height = 576, threads = 1, aa = 2;
    int chunk_start = -1, chunk_count = -1;
    bool json = false;
    for (int i = 1; i < argc; i++) {
        std::string a = argv[i];
        auto next = [&](void) -> const char* { return (i + 1 < argc) ? argv[++i] : "0"; };
        if (a == "--frames") frames = std::atoi(next());
        else if (a == "--width") width = std::atoi(next());
        else if (a == "--height") height = std::atoi(next());
        else if (a == "--threads") threads = std::atoi(next());
        else if (a == "--aa") aa = std::atoi(next());
        else if (a == "--chunk") { chunk_start = std::atoi(next()); chunk_count = std::atoi(next()); }
        else if (a == "--json") json = true;
        else if (a == "--help" || a == "-h") {
            std::printf("usage: %s [--frames N] [--width W] [--height H] [--threads T] [--aa N] [--chunk START COUNT] [--json]\n", argv[0]);
            return 0;
        }
    }
    if (frames <= 0 || width <= 0 || height <= 0) {
        std::fprintf(stderr, "invalid frame/size\n");
        return 2;
    }
    if (threads < 1) threads = 1;
    if (aa < 1) aa = 1;
    if (aa > 4) aa = 4;
    init_scene();

    int start = chunk_start >= 0 ? chunk_start : 0;
    int count = chunk_count >= 0 ? chunk_count : frames - start;
    if (start < 0) start = 0;
    if (start >= frames) count = 0;
    if (start + count > frames) count = frames - start;

    auto t0 = std::chrono::steady_clock::now();
    uint64_t checksum = 0;
    if (threads == 1 || count <= 1) {
        for (int k = 0; k < count; k++) {
            FrameOut o = render_frame(start + k, width, height, frames, aa);
            checksum ^= o.checksum;
        }
    } else {
        std::vector<std::thread> pool;
        std::vector<uint64_t> sums(threads, 0);
        int per = count / threads, rem = count % threads, cursor = 0;
        for (int t = 0; t < threads; t++) {
            int n = per + (t < rem ? 1 : 0);
            int s = start + cursor;
            cursor += n;
            if (n == 0) continue;
            pool.emplace_back([&, s, n, t]() {
                uint64_t acc = 0;
                for (int k = 0; k < n; k++) acc ^= render_frame(s + k, width, height, frames, aa).checksum;
                sums[t] = acc;
            });
        }
        for (auto& th : pool) th.join();
        for (int t = 0; t < threads; t++) checksum ^= sums[t];
    }
    auto t1 = std::chrono::steady_clock::now();
    double sec = std::chrono::duration<double>(t1 - t0).count();
    struct rusage ru;
    double cpu_sec = 0.0;
    if (getrusage(RUSAGE_SELF, &ru) == 0) {
        cpu_sec = ru.ru_utime.tv_sec + ru.ru_utime.tv_usec / 1e6 +
                  ru.ru_stime.tv_sec + ru.ru_stime.tv_usec / 1e6;
    }
    if (json) {
        std::printf("{\"frames\":%d,\"start\":%d,\"width\":%d,\"height\":%d,\"threads\":%d,"
                    "\"sec\":%.3f,\"sec_per_frame\":%.4f,\"cpu_sec\":%.2f,\"checksum\":\"%016llx\"}\n",
                    count, start, width, height, threads, sec,
                    count > 0 ? sec / count : 0.0, cpu_sec, (unsigned long long)checksum);
    } else {
        std::printf("frames=%d start=%d %dx%d threads=%d sec=%.3f sec/frame=%.4f cpu=%.2fs checksum=%016llx\n",
                    count, start, width, height, threads, sec,
                    count > 0 ? sec / count : 0.0, cpu_sec, (unsigned long long)checksum);
    }
    return 0;
}