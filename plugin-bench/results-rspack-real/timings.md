# Real Rspack `builtin:swc-next-loader` End-to-End Timings

App: real bundleable React + TypeScript SPA (**20,201 modules**, **10.32 MB**).
Full Rspack build (module resolution + `builtin:swc-next-loader` + JS parsing + module graph + chunking + bundle codegen + emit to disk, `cache: false`).

Stock Rspack `builtin:swc-loader` (no plugins) reference: Warm p50 **589.2 ms** (mean 620.4 ms), Cold p50 **662.2 ms** (mean 661.4 ms).

Samples: 250 (5 warm rounds + 5 cold processes per scenario/path). Primary value is **p50 (median)** in **ms / full build**.

| Workload (edits) | Path | Warm build (p50) | Warm vs. Native | Cold build (p50) | Cold vs. Native |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (Rspack) (5000) | No plugin | 570.5 (mean 576.8) [537.2–617.6] | 0.99× | 583.7 (mean 599.3) [569.3–638.9] | 0.97× |
| Styled-components (Rspack) (5000) | JS | 819.2 (mean 829.6) [773.0–891.8] | 1.41× | 795.3 (mean 815.3) [788.9–852.3] | 1.32× |
| Styled-components (Rspack) (5000) | Native | 579.1 (mean 593.7) [555.4–642.9] | 1.00× | 603.2 (mean 596.4) [566.7–621.7] | 1.00× |
| Styled-components (Rspack) (5000) | Wasm | 574.0 (mean 593.8) [551.5–646.8] | 0.99× | 632.9 (mean 632.3) [595.2–672.5] | 1.05× |
| React JSX 去属性 (Rspack) (15000) | No plugin | 631.8 (mean 611.0) [544.0–670.3] | 1.13× | 579.1 (mean 583.6) [564.1–606.1] | 0.99× |
| React JSX 去属性 (Rspack) (15000) | JS | 797.5 (mean 818.2) [744.6–906.0] | 1.43× | 765.8 (mean 781.4) [757.8–815.8] | 1.31× |
| React JSX 去属性 (Rspack) (15000) | Native | 557.9 (mean 573.2) [538.1–617.8] | 1.00× | 585.3 (mean 599.4) [577.1–629.9] | 1.00× |
| React JSX 去属性 (Rspack) (15000) | Wasm | 575.2 (mean 584.8) [569.5–605.7] | 1.03× | 603.7 (mean 607.5) [578.1–638.3] | 1.03× |
| import.meta.env (Rspack) (15000) | No plugin | 579.9 (mean 600.4) [555.0–657.2] | 0.95× | 579.3 (mean 576.8) [564.4–588.8] | 1.02× |
| import.meta.env (Rspack) (15000) | JS | 811.1 (mean 805.5) [755.5–851.8] | 1.33× | 810.8 (mean 1183.0) [797.2–1942.2] | 1.43× |
| import.meta.env (Rspack) (15000) | Native | 610.9 (mean 994.8) [601.6–1765.2] | 1.00× | 567.8 (mean 570.8) [558.7–584.9] | 1.00× |
| import.meta.env (Rspack) (15000) | Wasm | 616.6 (mean 621.7) [607.9–637.9] | 1.01× | 580.8 (mean 596.1) [575.3–629.8] | 1.02× |
| Three-plugin chain (Rspack) (35000) | No plugin | 626.4 (mean 664.9) [605.8–754.0] | 1.12× | 578.6 (mean 587.6) [564.0–615.6] | 0.98× |
| Three-plugin chain (Rspack) (35000) | JS | 766.2 (mean 766.9) [754.0–780.4] | 1.37× | 781.0 (mean 798.3) [776.5–830.5] | 1.33× |
| Three-plugin chain (Rspack) (35000) | Native | 560.8 (mean 598.6) [549.6–673.6] | 1.00× | 588.5 (mean 589.8) [566.9–611.7] | 1.00× |
| Three-plugin chain (Rspack) (35000) | Wasm | 606.6 (mean 608.7) [562.2–659.3] | 1.08× | 633.3 (mean 646.5) [587.5–718.0] | 1.08× |
| Three-plugin chain 原始零命中 (Rspack) (0) | No plugin | 571.1 (mean 572.6) [556.8–591.0] | 1.02× | 606.3 (mean 600.9) [576.1–623.7] | 1.08× |
| Three-plugin chain 原始零命中 (Rspack) (0) | JS | 789.7 (mean 805.1) [761.3–865.0] | 1.41× | 858.0 (mean 858.5) [770.6–952.2] | 1.53× |
| Three-plugin chain 原始零命中 (Rspack) (0) | Native | 559.5 (mean 559.4) [555.2–563.2] | 1.00× | 560.3 (mean 574.1) [545.3–609.7] | 1.00× |
| Three-plugin chain 原始零命中 (Rspack) (0) | Wasm | 560.2 (mean 563.7) [553.4–577.8] | 1.00× | 603.4 (mean 616.4) [584.6–658.0] | 1.08× |
| Empty plugin (Rspack) (0) | No plugin | 592.8 (mean 593.9) [561.5–626.0] | 1.10× | 628.3 (mean 653.5) [602.7–718.3] | 1.00× |
| Empty plugin (Rspack) (0) | JS | 713.0 (mean 720.0) [701.5–743.3] | 1.33× | 819.5 (mean 808.2) [779.3–830.4] | 1.31× |
| Empty plugin (Rspack) (0) | Native | 536.7 (mean 537.6) [526.7–549.9] | 1.00× | 627.4 (mean 623.3) [577.9–668.2] | 1.00× |
| Empty plugin (Rspack) (0) | Wasm | 529.8 (mean 536.3) [528.9–550.3] | 0.99× | 617.8 (mean 625.8) [592.1–664.4] | 0.98× |
