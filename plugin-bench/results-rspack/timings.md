# SWC Next Rspack-Style Parallel (8T) Plugin Timings

Corpus: `react-dashboard` (24,148 files / 12.9 MB). Rust worker pool: **8 threads** (No plugin / Native / Wasm run 100% in parallel in Rust; JS runs Rust parse/transform/codegen across 8 threads and dispatches plugin AST hooks to the single Node.js V8 main thread via N-API `ThreadsafeFunction`, matching Rspack's architecture).

Samples: 552 (3 warm processes × 6 rounds + 5 cold processes). Values are `mean; p50 [p10–p90]` in **ms / corpus**.

| Workload (edits) | Path | Warm end-to-end | Warm vs. Native | Cold end-to-end | Cold vs. Native |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (Rspack 8T) (3000) | No plugin | 16.29; 16.21 [16.09–16.74] | 0.95× | 17.01; 17.01 [16.85–17.18] | 0.92× |
| Styled-components (Rspack 8T) (3000) | JS | 263.74; 259.56 [256.62–264.71] | 15.30× | 313.78; 313.86 [312.36–315.13] | 16.97× |
| Styled-components (Rspack 8T) (3000) | Native | 17.23; 17.11 [16.99–17.55] | 1.00× | 18.49; 18.31 [18.15–18.99] | 1.00× |
| Styled-components (Rspack 8T) (3000) | Wasm | 19.45; 19.34 [19.26–19.80] | 1.13× | 53.60; 54.55 [51.31–55.54] | 2.90× |
| React JSX 去属性 (Rspack 8T) (6060) | No plugin | 16.27; 15.98 [15.91–16.58] | 0.89× | 16.79; 16.80 [16.73–16.85] | 0.86× |
| React JSX 去属性 (Rspack 8T) (6060) | JS | 254.08; 252.67 [248.68–257.25] | 13.93× | 305.01; 305.64 [303.13–306.25] | 15.63× |
| React JSX 去属性 (Rspack 8T) (6060) | Native | 18.24; 17.71 [17.54–17.91] | 1.00× | 19.51; 18.93 [18.86–20.70] | 1.00× |
| React JSX 去属性 (Rspack 8T) (6060) | Wasm | 25.75; 24.88 [24.77–25.19] | 1.41× | 66.42; 67.23 [64.89–67.35] | 3.40× |
| import.meta.env (Rspack 8T) (6120) | No plugin | 16.26; 16.23 [16.18–16.31] | 0.91× | 17.07; 17.13 [16.93–17.17] | 0.88× |
| import.meta.env (Rspack 8T) (6120) | JS | 260.79; 263.05 [253.60–263.90] | 14.57× | 314.74; 312.94 [310.11–321.41] | 16.16× |
| import.meta.env (Rspack 8T) (6120) | Native | 17.90; 17.84 [17.75–18.09] | 1.00× | 19.48; 19.45 [19.07–19.94] | 1.00× |
| import.meta.env (Rspack 8T) (6120) | Wasm | 23.13; 23.03 [22.87–23.65] | 1.29× | 66.81; 66.84 [64.87–68.89] | 3.43× |
| Three-plugin chain (Rspack 8T) (15180) | No plugin | 16.93; 16.71 [16.59–16.99] | 0.82× | 17.73; 17.50 [17.38–18.32] | 0.74× |
| Three-plugin chain (Rspack 8T) (15180) | JS | 276.35; 278.51 [268.99–280.92] | 13.40× | 336.97; 337.09 [329.57–345.18] | 13.98× |
| Three-plugin chain (Rspack 8T) (15180) | Native | 20.62; 20.54 [20.37–21.08] | 1.00× | 24.11; 23.55 [22.74–26.04] | 1.00× |
| Three-plugin chain (Rspack 8T) (15180) | Wasm | 35.82; 35.66 [35.46–36.38] | 1.74× | 148.22; 147.50 [146.83–149.95] | 6.15× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | No plugin | 15.99; 15.86 [15.79–16.37] | 0.82× | 16.62; 16.61 [16.55–16.68] | 0.74× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | JS | 265.36; 265.97 [263.23–268.18] | 13.64× | 319.64; 320.48 [316.78–322.00] | 14.15× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | Native | 19.46; 19.40 [19.28–19.67] | 1.00× | 22.59; 21.59 [21.39–24.76] | 1.00× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | Wasm | 28.52; 28.47 [28.38–28.77] | 1.47× | 139.73; 139.46 [138.92–140.73] | 6.19× |
| Empty plugin (Rspack 8T) (0) | No plugin | 15.85; 15.83 [15.72–15.96] | 0.96× | 16.64; 16.63 [16.58–16.72] | 0.92× |
| Empty plugin (Rspack 8T) (0) | JS | 247.86; 248.21 [245.85–251.16] | 15.03× | 300.32; 298.14 [296.90–304.88] | 16.68× |
| Empty plugin (Rspack 8T) (0) | Native | 16.50; 16.46 [16.36–16.66] | 1.00× | 18.00; 17.66 [17.51–18.83] | 1.00× |
| Empty plugin (Rspack 8T) (0) | Wasm | 17.19; 17.15 [17.08–17.28] | 1.04× | 35.01; 35.55 [33.83–35.78] | 1.95× |
