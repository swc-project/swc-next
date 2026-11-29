# SWC Next Transform Plugin Timings

## Warm: Plugin Logic, Full Plugin Routine, and End-to-End

Timing cells show `mean; p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus mean by the number of files. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.

Warm plugin measures walking and editing ESTree in JS, traversing and mutating the host `Ast` in place in Native, or traversing and editing the full `ffi2` AST in Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and host AST validation/application where applicable. Native/Wasm include cache lookups, and Wasm instantiates a fresh pooled instance on each pass. Warm timings exclude the first Native library load and Wasm compilation.

| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 87 / 0 | — | — | 0.325; 0.315 [0.288–0.377] | 3.738 | -0.079 / 0.80× |
| Styled-components (React Boilerplate) | JS | 87 / 29 | 0.160; 0.156 [0.145–0.174] | 0.911; 0.904 [0.792–1.017] | 1.484; 1.454 [1.317–1.683] | 17.057 | +1.079 / 3.67× |
| Styled-components (React Boilerplate) | Native | 87 / 29 | 0.009; 0.008 [0.008–0.009] | 0.021; 0.021 [0.020–0.022] | 0.405; 0.396 [0.361–0.447] | 4.651 | +0.000 / 1.00× |
| Styled-components (React Boilerplate) | Wasm | 87 / 29 | 0.028; 0.028 [0.026–0.030] | 0.954; 0.928 [0.861–1.064] | 1.402; 1.353 [1.271–1.562] | 16.115 | +0.997 / 3.47× |
| Styled-components (controlled) | No plugin | 8 / 0 | — | — | 0.211; 0.208 [0.201–0.224] | 26.419 | -0.037 / 0.85× |
| Styled-components (controlled) | JS | 8 / 140 | 0.179; 0.176 [0.170–0.185] | 0.729; 0.721 [0.616–0.851] | 0.998; 0.987 [0.870–1.137] | 124.695 | +0.749 / 4.02× |
| Styled-components (controlled) | Native | 8 / 140 | 0.014; 0.012 [0.011–0.016] | 0.015; 0.014 [0.013–0.018] | 0.248; 0.242 [0.232–0.274] | 31.049 | +0.000 / 1.00× |
| Styled-components (controlled) | Wasm | 8 / 140 | 0.079; 0.077 [0.074–0.085] | 0.446; 0.435 [0.413–0.476] | 0.689; 0.667 [0.634–0.771] | 86.075 | +0.440 / 2.77× |
| React JSX attribute removal | No plugin | 95 / 0 | — | — | 0.555; 0.541 [0.500–0.616] | 5.842 | -0.107 / 0.84× |
| React JSX attribute removal | JS | 95 / 279 | 0.297; 0.292 [0.280–0.317] | 1.524; 1.524 [1.344–1.738] | 2.309; 2.287 [2.080–2.560] | 24.302 | +1.646 / 3.49× |
| React JSX attribute removal | Native | 95 / 279 | 0.034; 0.033 [0.032–0.036] | 0.047; 0.047 [0.046–0.050] | 0.662; 0.648 [0.600–0.723] | 6.971 | +0.000 / 1.00× |
| React JSX attribute removal | Wasm | 95 / 279 | 0.240; 0.238 [0.232–0.247] | 1.444; 1.435 [1.352–1.556] | 2.144; 2.085 [1.963–2.367] | 22.570 | +1.482 / 3.24× |
| `import.meta.env` replacement | No plugin | 8 / 0 | — | — | 0.211; 0.207 [0.202–0.222] | 26.339 | -0.025 / 0.89× |
| `import.meta.env` replacement | JS | 8 / 416 | 0.237; 0.234 [0.227–0.244] | 0.740; 0.723 [0.642–0.865] | 0.995; 0.981 [0.873–1.133] | 124.364 | +0.759 / 4.21× |
| `import.meta.env` replacement | Native | 8 / 416 | 0.018; 0.018 [0.017–0.018] | 0.019; 0.019 [0.018–0.020] | 0.236; 0.230 [0.222–0.251] | 29.525 | +0.000 / 1.00× |
| `import.meta.env` replacement | Wasm | 8 / 416 | 0.185; 0.184 [0.179–0.194] | 0.533; 0.527 [0.500–0.570] | 0.752; 0.739 [0.711–0.794] | 94.005 | +0.516 / 3.18× |
| Three-plugin chain | No plugin | 8 / 0 | — | — | 0.210; 0.207 [0.202–0.217] | 26.280 | -0.064 / 0.77× |
| Three-plugin chain | JS | 8 / 835 | 0.283; 0.279 [0.269–0.296] | 0.779; 0.782 [0.678–0.889] | 1.068; 1.058 [0.951–1.202] | 133.553 | +0.794 / 3.89× |
| Three-plugin chain | Native | 8 / 834 | 0.049; 0.048 [0.046–0.051] | 0.052; 0.052 [0.049–0.055] | 0.274; 0.270 [0.261–0.291] | 34.294 | +0.000 / 1.00× |
| Three-plugin chain | Wasm | 8 / 834 | 0.438; 0.435 [0.423–0.455] | 1.464; 1.449 [1.401–1.535] | 1.695; 1.682 [1.617–1.786] | 211.831 | +1.420 / 6.18× |
| Empty plugin | No plugin | 8 / 0 | — | — | 0.208; 0.203 [0.199–0.213] | 26.015 | -0.008 / 0.96× |
| Empty plugin | JS | 8 / 0 | 0.144; 0.143 [0.137–0.151] | 0.643; 0.624 [0.550–0.755] | 0.903; 0.891 [0.776–0.997] | 112.819 | +0.686 / 4.18× |
| Empty plugin | Native | 8 / 0 | 0.000; 0.000 [0.000–0.000] | 0.002; 0.002 [0.001–0.002] | 0.216; 0.212 [0.207–0.231] | 27.011 | +0.000 / 1.00× |
| Empty plugin | Wasm | 8 / 0 | 0.000; 0.000 [0.000–0.000] | 0.125; 0.123 [0.108–0.140] | 0.345; 0.340 [0.321–0.363] | 43.081 | +0.129 / 1.59× |

## Warm: Plugin Timings vs. Native

Each cell compares arithmetic means with Native as `Δms per corpus / ratio`.

| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |
| --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | +0.151 / 18.62× | +0.019 / 3.26× | +0.890 / 43.38× | +0.933 / 45.43× |
| Styled-components (controlled) | +0.165 / 13.04× | +0.065 / 5.73× | +0.714 / 47.98× | +0.431 / 29.35× |
| React JSX attribute removal | +0.263 / 8.81× | +0.206 / 7.11× | +1.477 / 32.12× | +1.396 / 30.42× |
| `import.meta.env` replacement | +0.219 / 13.27× | +0.168 / 10.38× | +0.720 / 38.15× | +0.514 / 27.51× |
| Three-plugin chain | +0.234 / 5.82× | +0.390 / 9.01× | +0.726 / 14.88× | +1.411 / 27.97× |
| Empty plugin | — | — | +0.641 / 405.15× | +0.123 / 78.67× |

The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.
Median measurement floor in instrumented processes: about 41 ns between consecutive JS clock reads; about 19 / 24 ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.

## Cold Timings

Cold end-to-end measures the first full corpus pass in a fresh Node process, including plugin lookup, loading or compilation, instantiation, and execution where applicable. The first `transformSync` call is also reported separately. Both exclude process startup, binding import, and corpus loading. The system page cache is not cleared. Timing cells show `mean; p50 [p10–p90]` in milliseconds.

| Workload | Path | Cold end-to-end (corpus) | First call | Binding import | Total child-process time |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 1.248; 1.237 [1.205–1.319] | 0.379; 0.376 [0.365–0.397] | 5.527; 5.453 [5.269–5.783] | 63.575; 62.904 [61.359–65.796] |
| Styled-components (React Boilerplate) | JS | 8.325; 8.247 [8.096–8.738] | 1.672; 1.670 [1.625–1.718] | 5.469; 5.441 [5.255–5.775] | 71.894; 71.796 [69.643–74.260] |
| Styled-components (React Boilerplate) | Native | 1.825; 1.799 [1.742–1.884] | 0.830; 0.804 [0.768–0.851] | 5.449; 5.393 [5.252–5.708] | 63.996; 64.243 [61.817–66.147] |
| Styled-components (React Boilerplate) | Wasm | 31.138; 31.084 [30.791–31.433] | 29.096; 29.077 [28.830–29.388] | 5.456; 5.379 [5.271–5.731] | 93.278; 93.253 [91.212–94.813] |
| Styled-components (controlled) | No plugin | 0.808; 0.806 [0.778–0.844] | 0.389; 0.388 [0.373–0.408] | 5.536; 5.413 [5.235–5.628] | 63.190; 62.417 [60.757–64.444] |
| Styled-components (controlled) | JS | 7.623; 7.428 [7.124–7.771] | 2.066; 1.975 [1.931–2.119] | 5.469; 5.444 [5.283–5.692] | 69.742; 69.118 [66.951–71.673] |
| Styled-components (controlled) | Native | 1.302; 1.285 [1.238–1.384] | 0.823; 0.813 [0.781–0.878] | 5.522; 5.480 [5.271–5.712] | 63.918; 63.469 [61.218–66.022] |
| Styled-components (controlled) | Wasm | 30.315; 30.049 [29.811–30.506] | 29.363; 29.122 [28.869–29.551] | 5.450; 5.364 [5.211–5.748] | 93.071; 91.874 [89.977–93.892] |
| React JSX attribute removal | No plugin | 1.535; 1.532 [1.481–1.608] | 0.387; 0.382 [0.370–0.409] | 5.496; 5.431 [5.254–5.728] | 63.986; 63.577 [61.193–67.311] |
| React JSX attribute removal | JS | 11.109; 11.057 [10.806–11.456] | 1.687; 1.667 [1.642–1.752] | 5.468; 5.392 [5.255–5.816] | 74.786; 73.725 [72.258–77.704] |
| React JSX attribute removal | Native | 2.169; 2.112 [2.037–2.276] | 0.862; 0.804 [0.769–0.920] | 5.537; 5.451 [5.295–5.785] | 65.227; 64.710 [61.867–69.241] |
| React JSX attribute removal | Wasm | 39.540; 39.408 [39.041–40.455] | 36.702; 36.577 [36.076–37.662] | 5.435; 5.392 [5.232–5.670] | 102.747; 101.772 [99.527–107.914] |
| `import.meta.env` replacement | No plugin | 0.825; 0.810 [0.783–0.869] | 0.394; 0.390 [0.376–0.415] | 5.467; 5.424 [5.243–5.688] | 63.426; 62.296 [60.677–67.284] |
| `import.meta.env` replacement | JS | 7.536; 7.519 [7.338–7.777] | 1.932; 1.928 [1.871–1.980] | 5.508; 5.494 [5.321–5.734] | 69.855; 69.474 [67.874–72.478] |
| `import.meta.env` replacement | Native | 1.336; 1.293 [1.246–1.410] | 0.861; 0.823 [0.787–0.929] | 5.476; 5.427 [5.260–5.766] | 63.556; 62.996 [61.390–66.434] |
| `import.meta.env` replacement | Wasm | 40.776; 40.386 [40.089–40.689] | 39.739; 39.373 [39.088–39.684] | 5.485; 5.375 [5.209–5.699] | 103.830; 103.225 [100.389–106.415] |
| Three-plugin chain | No plugin | 0.812; 0.805 [0.781–0.843] | 0.391; 0.387 [0.374–0.412] | 5.554; 5.479 [5.295–5.909] | 63.651; 63.779 [61.315–65.350] |
| Three-plugin chain | JS | 8.510; 8.473 [8.232–8.794] | 2.209; 2.203 [2.148–2.282] | 5.482; 5.446 [5.311–5.732] | 70.439; 70.643 [68.275–72.534] |
| Three-plugin chain | Native | 1.901; 1.894 [1.814–2.022] | 1.367; 1.355 [1.293–1.455] | 5.472; 5.430 [5.280–5.659] | 64.540; 63.463 [62.044–67.326] |
| Three-plugin chain | Wasm | 103.150; 102.987 [102.070–104.377] | 101.158; 100.995 [100.101–102.356] | 5.454; 5.407 [5.260–5.663] | 165.744; 165.491 [163.154–167.839] |
| Empty plugin | No plugin | 0.800; 0.800 [0.774–0.827] | 0.387; 0.384 [0.373–0.404] | 5.401; 5.390 [5.225–5.565] | 63.102; 63.011 [60.679–65.894] |
| Empty plugin | JS | 6.527; 6.564 [6.280–6.743] | 1.722; 1.715 [1.677–1.803] | 5.470; 5.410 [5.268–5.763] | 68.636; 68.212 [66.705–70.508] |
| Empty plugin | Native | 1.171; 1.109 [1.059–1.204] | 0.722; 0.672 [0.637–0.733] | 5.674; 5.461 [5.245–5.879] | 64.170; 63.434 [61.184–68.530] |
| Empty plugin | Wasm | 15.055; 15.011 [14.794–15.339] | 14.460; 14.426 [14.236–14.743] | 5.466; 5.438 [5.252–5.659] | 77.629; 77.227 [75.172–80.802] |

See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.
