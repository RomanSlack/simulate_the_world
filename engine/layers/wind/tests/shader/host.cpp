// Runs probe.slang (compiled to C++) over the frames and queries on stdin; see contract.rs.
#include PROBE
#include <cstdio>
#include <vector>

int main()
{
    uint32_t n[2];
    if (fread(n, 4, 2, stdin) != 2) return 1;
    std::vector<Vector<float, 4>> rows(n[0]), results(n[1]);
    std::vector<Query_0> queries(n[1]);
    if (fread(rows.data(), 16, n[0], stdin) != n[0]) return 2;
    if (fread(queries.data(), sizeof(Query_0), n[1], stdin) != n[1]) return 3;
    GlobalParams_0 g = {};
    g.rows_0 = {rows.data(), rows.size()};
    g.queries_0 = {queries.data(), queries.size()};
    g.results_0.data = results.data();
    g.results_0.count = results.size();
    ComputeVaryingInput v = {};
    v.endGroupID = {n[1], 1, 1};
    probe(&v, nullptr, &g);
    return fwrite(results.data(), 16, n[1], stdout) == n[1] ? 0 : 4;
}
