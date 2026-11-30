# SWC Next Rspack-Style Parallel (8T) Plugin Timings

Corpus: `react-dashboard` (24,148 files / 12.9 MB). Rust worker pool: **8 threads** (No plugin / Native / Wasm run 100% in parallel in Rust; JS runs Rust parse/transform/codegen across 8 threads and dispatches plugin AST hooks to the single Node.js V8 main thread via N-API `ThreadsafeFunction`, matching Rspack's architecture).

Samples: 552 (3 warm processes × 6 rounds + 5 cold processes). Values are `mean; p50 [p10–p90]` in **ms / corpus**.

| Workload (edits) | Path | Warm end-to-end | Warm vs. Native | Cold end-to-end | Cold vs. Native |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (Rspack 8T) (3000) | No plugin | 17.90; 17.67 [16.70–19.20] | 0.84× | 19.19; 18.62 [18.13–20.53] | 0.75× |
| Styled-components (Rspack 8T) (3000) | JS | 279.34; 278.81 [259.92–289.49] | 13.05× | 362.80; 360.67 [341.02–386.57] | 14.24× |
| Styled-components (Rspack 8T) (3000) | Native | 21.41; 21.07 [20.50–22.70] | 1.00× | 25.48; 24.08 [22.25–29.32] | 1.00× |
| Styled-components (Rspack 8T) (3000) | Wasm | 182.68; 179.27 [174.60–192.75] | 8.53× | 234.07; 234.70 [219.37–249.30] | 9.19× |
| React JSX 去属性 (Rspack 8T) (6060) | No plugin | 18.15; 17.81 [16.71–18.69] | 0.84× | 18.11; 18.05 [17.19–19.02] | 0.74× |
| React JSX 去属性 (Rspack 8T) (6060) | JS | 278.88; 269.44 [256.27–311.62] | 12.90× | 335.41; 341.95 [318.24–349.84] | 13.74× |
| React JSX 去属性 (Rspack 8T) (6060) | Native | 21.61; 21.37 [20.90–22.69] | 1.00× | 24.41; 24.41 [23.37–25.41] | 1.00× |
| React JSX 去属性 (Rspack 8T) (6060) | Wasm | 183.26; 181.46 [176.83–193.44] | 8.48× | 234.06; 230.47 [229.12–242.00] | 9.59× |
| import.meta.env (Rspack 8T) (6120) | No plugin | 17.59; 17.42 [16.73–18.41] | 0.75× | 18.88; 19.14 [17.94–19.58] | 0.72× |
| import.meta.env (Rspack 8T) (6120) | JS | 296.09; 285.21 [269.27–320.04] | 12.69× | 356.48; 363.76 [335.98–372.65] | 13.65× |
| import.meta.env (Rspack 8T) (6120) | Native | 23.33; 22.07 [21.16–27.75] | 1.00× | 26.11; 25.49 [23.71–28.66] | 1.00× |
| import.meta.env (Rspack 8T) (6120) | Wasm | 188.10; 181.37 [176.33–204.52] | 8.06× | 242.14; 234.98 [225.14–264.78] | 9.27× |
| Three-plugin chain (Rspack 8T) (15180) | No plugin | 18.78; 18.71 [16.94–20.44] | 0.45× | 19.47; 20.27 [17.99–20.48] | 0.41× |
| Three-plugin chain (Rspack 8T) (15180) | JS | 310.99; 296.89 [281.14–330.13] | 7.48× | 372.62; 376.03 [347.66–394.43] | 7.76× |
| Three-plugin chain (Rspack 8T) (15180) | Native | 41.56; 40.99 [39.96–43.19] | 1.00× | 48.03; 48.03 [43.67–51.98] | 1.00× |
| Three-plugin chain (Rspack 8T) (15180) | Wasm | 555.23; 544.57 [532.45–590.29] | 13.36× | 694.34; 682.05 [659.79–741.42] | 14.46× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | No plugin | 18.19; 17.82 [16.49–19.98] | 0.44× | 18.55; 18.79 [17.46–19.41] | 0.41× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | JS | 288.39; 276.05 [266.85–302.97] | 7.01× | 366.05; 369.26 [331.14–398.25] | 8.05× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | Native | 41.15; 40.39 [39.18–44.07] | 1.00× | 45.46; 45.43 [42.70–48.32] | 1.00× |
| Three-plugin chain 原始零命中 (Rspack 8T) (0) | Wasm | 546.43; 545.59 [529.05–567.06] | 13.28× | 708.08; 681.50 [657.49–785.58] | 15.57× |
| Empty plugin (Rspack 8T) (0) | No plugin | 17.51; 17.26 [16.27–19.08] | 0.81× | 18.22; 17.95 [17.22–19.34] | 0.76× |
| Empty plugin (Rspack 8T) (0) | JS | 277.29; 261.99 [247.93–316.29] | 12.76× | 336.42; 332.98 [319.18–355.18] | 13.98× |
| Empty plugin (Rspack 8T) (0) | Native | 21.74; 20.63 [20.27–25.60] | 1.00× | 24.06; 24.63 [21.73–25.89] | 1.00× |
| Empty plugin (Rspack 8T) (0) | Wasm | 182.28; 179.74 [173.85–196.84] | 8.39× | 204.46; 200.82 [198.00–214.58] | 8.50× |
