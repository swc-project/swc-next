# SWC Next Transform Plugin Timings

## Warm: Plugin Logic, Full Plugin Routine, and End-to-End

Timing cells show `mean; p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus mean by the number of files. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.

Warm plugin measures walking and editing ESTree in JS, or scanning the AST projection and building an edit buffer in Native/Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and updates to the host AST. Native/Wasm include cache lookups, and Wasm still creates a fresh instance on each pass. Warm timings exclude the first Native library load and Wasm compilation.

| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 87 / 0 | — | — | 0.325; 0.314 [0.293–0.369] | 3.732 | -0.179 / 0.65× |
| Styled-components (React Boilerplate) | JS | 87 / 29 | 0.158; 0.155 [0.146–0.169] | 0.914; 0.901 [0.802–1.039] | 1.465; 1.458 [1.335–1.601] | 16.839 | +0.962 / 2.91× |
| Styled-components (React Boilerplate) | Native | 87 / 29 | 0.015; 0.015 [0.014–0.016] | 0.121; 0.121 [0.113–0.127] | 0.503; 0.496 [0.461–0.553] | 5.785 | +0.000 / 1.00× |
| Styled-components (React Boilerplate) | Wasm | 87 / 29 | 0.133; 0.132 [0.128–0.139] | 1.665; 1.664 [1.587–1.753] | 2.103; 2.090 [1.966–2.253] | 24.177 | +1.600 / 4.18× |
| Styled-components (controlled) | No plugin | 8 / 0 | — | — | 0.212; 0.206 [0.200–0.223] | 26.445 | -0.154 / 0.58× |
| Styled-components (controlled) | JS | 8 / 140 | 0.181; 0.178 [0.171–0.187] | 0.725; 0.690 [0.612–0.870] | 0.989; 0.973 [0.869–1.116] | 123.610 | +0.623 / 2.70× |
| Styled-components (controlled) | Native | 8 / 140 | 0.013; 0.013 [0.012–0.014] | 0.138; 0.136 [0.129–0.148] | 0.366; 0.363 [0.348–0.387] | 45.714 | +0.000 / 1.00× |
| Styled-components (controlled) | Wasm | 8 / 140 | 0.160; 0.160 [0.153–0.166] | 0.518; 0.518 [0.489–0.553] | 0.753; 0.748 [0.715–0.799] | 94.115 | +0.387 / 2.06× |
| React JSX attribute removal | No plugin | 95 / 0 | — | — | 0.551; 0.540 [0.508–0.603] | 5.800 | -0.304 / 0.64× |
| React JSX attribute removal | JS | 95 / 279 | 0.295; 0.294 [0.281–0.308] | 1.516; 1.473 [1.336–1.727] | 2.300; 2.300 [2.082–2.473] | 24.208 | +1.445 / 2.69× |
| React JSX attribute removal | Native | 95 / 279 | 0.014; 0.014 [0.013–0.015] | 0.248; 0.247 [0.230–0.268] | 0.855; 0.849 [0.798–0.902] | 9.002 | +0.000 / 1.00× |
| React JSX attribute removal | Wasm | 95 / 279 | 0.070; 0.070 [0.067–0.075] | 1.954; 1.947 [1.855–2.030] | 2.611; 2.577 [2.440–2.774] | 27.482 | +1.756 / 3.05× |
| `import.meta.env` replacement | No plugin | 8 / 0 | — | — | 0.208; 0.206 [0.199–0.217] | 25.953 | -0.135 / 0.61× |
| `import.meta.env` replacement | JS | 8 / 416 | 0.234; 0.235 [0.227–0.241] | 0.726; 0.692 [0.630–0.862] | 0.982; 0.979 [0.870–1.073] | 122.786 | +0.640 / 2.87× |
| `import.meta.env` replacement | Native | 8 / 416 | 0.015; 0.015 [0.014–0.016] | 0.130; 0.128 [0.121–0.144] | 0.343; 0.340 [0.327–0.365] | 42.846 | +0.000 / 1.00× |
| `import.meta.env` replacement | Wasm | 8 / 416 | 0.058; 0.058 [0.055–0.062] | 0.412; 0.415 [0.386–0.436] | 0.631; 0.629 [0.595–0.662] | 78.900 | +0.288 / 1.84× |
| Three-plugin chain | No plugin | 8 / 0 | — | — | 0.207; 0.205 [0.200–0.217] | 25.934 | -0.404 / 0.34× |
| Three-plugin chain | JS | 8 / 835 | 0.279; 0.277 [0.267–0.289] | 0.772; 0.760 [0.670–0.880] | 1.056; 1.053 [0.950–1.181] | 132.054 | +0.445 / 1.73× |
| Three-plugin chain | Native | 8 / 834 | 0.033; 0.033 [0.032–0.035] | 0.388; 0.387 [0.374–0.404] | 0.611; 0.608 [0.591–0.638] | 76.403 | +0.000 / 1.00× |
| Three-plugin chain | Wasm | 8 / 834 | 0.238; 0.238 [0.231–0.245] | 1.238; 1.240 [1.186–1.288] | 1.486; 1.476 [1.412–1.556] | 185.745 | +0.875 / 2.43× |
| Empty plugin | No plugin | 8 / 0 | — | — | 0.206; 0.204 [0.199–0.216] | 25.751 | -0.110 / 0.65× |
| Empty plugin | JS | 8 / 0 | 0.145; 0.145 [0.140–0.150] | 0.646; 0.628 [0.547–0.766] | 0.880; 0.878 [0.777–1.000] | 109.986 | +0.564 / 2.78× |
| Empty plugin | Native | 8 / 0 | 0.000; 0.000 [0.000–0.000] | 0.100; 0.098 [0.095–0.104] | 0.316; 0.313 [0.302–0.328] | 39.548 | +0.000 / 1.00× |
| Empty plugin | Wasm | 8 / 0 | 0.005; 0.005 [0.004–0.006] | 0.341; 0.341 [0.320–0.363] | 0.560; 0.556 [0.528–0.586] | 69.947 | +0.243 / 1.77× |

## Warm: Plugin Timings vs. Native

Each cell compares arithmetic means with Native as `Δms per corpus / ratio`.

| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |
| --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | +0.143 / 10.75× | +0.118 / 9.07× | +0.794 / 7.57× | +1.545 / 13.78× |
| Styled-components (controlled) | +0.168 / 14.15× | +0.147 / 12.51× | +0.587 / 5.25× | +0.380 / 3.75× |
| React JSX attribute removal | +0.281 / 21.55× | +0.057 / 5.14× | +1.268 / 6.11× | +1.706 / 7.88× |
| `import.meta.env` replacement | +0.220 / 15.92× | +0.044 / 3.96× | +0.596 / 5.57× | +0.281 / 3.16× |
| Three-plugin chain | +0.245 / 8.37× | +0.204 / 7.14× | +0.384 / 1.99× | +0.850 / 3.19× |
| Empty plugin | — | — | +0.547 / 6.49× | +0.241 / 3.42× |

The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.
Median measurement floor in instrumented processes: about 41 ns between consecutive JS clock reads; about 19 / 583 ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.

## Cold Timings

Cold end-to-end measures the first full corpus pass in a fresh Node process, including plugin lookup, loading or compilation, instantiation, and execution where applicable. The first `transformSync` call is also reported separately. Both exclude process startup, binding import, and corpus loading. The system page cache is not cleared. Timing cells show `mean; p50 [p10–p90]` in milliseconds.

| Workload | Path | Cold end-to-end (corpus) | First call | Binding import | Total child-process time |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 1.259; 1.259 [1.219–1.298] | 0.383; 0.379 [0.367–0.402] | 5.568; 5.564 [5.305–5.742] | 64.443; 64.120 [62.731–66.496] |
| Styled-components (React Boilerplate) | JS | 8.345; 8.352 [8.243–8.490] | 1.690; 1.671 [1.642–1.759] | 5.501; 5.480 [5.322–5.684] | 73.769; 73.540 [71.965–75.057] |
| Styled-components (React Boilerplate) | Native | 1.923; 1.892 [1.812–2.010] | 0.800; 0.779 [0.720–0.872] | 5.537; 5.500 [5.393–5.641] | 65.092; 64.762 [63.704–66.233] |
| Styled-components (React Boilerplate) | Wasm | 18.456; 18.467 [18.029–18.856] | 15.790; 15.848 [15.423–16.092] | 5.459; 5.490 [5.264–5.657] | 81.722; 81.059 [80.475–83.385] |
| Styled-components (controlled) | No plugin | 0.819; 0.818 [0.804–0.847] | 0.393; 0.391 [0.376–0.412] | 5.528; 5.528 [5.368–5.637] | 63.602; 63.327 [62.206–65.341] |
| Styled-components (controlled) | JS | 7.452; 7.413 [7.271–7.642] | 1.989; 1.991 [1.936–2.042] | 5.529; 5.470 [5.319–5.777] | 70.631; 70.520 [69.676–71.960] |
| Styled-components (controlled) | Native | 1.458; 1.460 [1.400–1.521] | 0.805; 0.806 [0.746–0.850] | 5.564; 5.566 [5.369–5.734] | 64.261; 64.009 [63.072–65.437] |
| Styled-components (controlled) | Wasm | 16.847; 16.818 [16.438–17.185] | 15.814; 15.765 [15.443–16.169] | 5.509; 5.509 [5.317–5.761] | 80.009; 79.402 [78.374–82.524] |
| React JSX attribute removal | No plugin | 1.563; 1.554 [1.498–1.607] | 0.388; 0.384 [0.364–0.415] | 5.452; 5.406 [5.340–5.633] | 71.007; 64.080 [63.171–66.800] |
| React JSX attribute removal | JS | 11.197; 11.200 [10.952–11.486] | 1.681; 1.675 [1.625–1.739] | 5.532; 5.523 [5.328–5.743] | 75.822; 75.504 [73.747–78.076] |
| React JSX attribute removal | Native | 2.355; 2.363 [2.260–2.438] | 0.798; 0.798 [0.749–0.850] | 5.572; 5.587 [5.365–5.765] | 65.797; 65.472 [64.438–67.744] |
| React JSX attribute removal | Wasm | 15.045; 15.036 [14.732–15.363] | 11.886; 11.903 [11.608–12.160] | 5.519; 5.521 [5.343–5.672] | 77.743; 77.633 [76.696–79.012] |
| `import.meta.env` replacement | No plugin | 0.816; 0.814 [0.788–0.846] | 0.391; 0.388 [0.376–0.405] | 5.464; 5.465 [5.231–5.665] | 63.695; 63.304 [62.189–65.134] |
| `import.meta.env` replacement | JS | 7.644; 7.617 [7.428–7.913] | 1.961; 1.948 [1.883–2.037] | 5.504; 5.470 [5.289–5.685] | 70.773; 70.486 [69.092–72.307] |
| `import.meta.env` replacement | Native | 1.418; 1.398 [1.322–1.461] | 0.804; 0.778 [0.737–0.833] | 5.611; 5.571 [5.411–5.764] | 64.546; 64.365 [63.382–65.817] |
| `import.meta.env` replacement | Wasm | 14.071; 13.636 [13.322–14.123] | 13.157; 12.762 [12.414–13.142] | 5.604; 5.470 [5.308–5.638] | 77.518; 76.803 [75.266–79.018] |
| Three-plugin chain | No plugin | 0.813; 0.815 [0.792–0.838] | 0.387; 0.384 [0.374–0.404] | 5.546; 5.530 [5.355–5.725] | 63.844; 63.419 [62.859–64.688] |
| Three-plugin chain | JS | 8.494; 8.480 [8.285–8.720] | 2.209; 2.209 [2.132–2.282] | 5.514; 5.524 [5.317–5.677] | 71.374; 71.125 [69.850–73.260] |
| Three-plugin chain | Native | 2.321; 2.309 [2.235–2.421] | 1.339; 1.338 [1.265–1.431] | 5.631; 5.496 [5.314–5.852] | 65.838; 65.298 [64.007–67.033] |
| Three-plugin chain | Wasm | 38.816; 38.765 [38.301–39.119] | 37.054; 36.994 [36.562–37.360] | 5.497; 5.496 [5.343–5.715] | 102.192; 101.897 [100.578–103.840] |
| Empty plugin | No plugin | 0.836; 0.810 [0.774–0.892] | 0.398; 0.389 [0.374–0.415] | 5.701; 5.497 [5.275–5.800] | 65.116; 63.613 [62.129–66.855] |
| Empty plugin | JS | 6.640; 6.579 [6.378–6.896] | 1.737; 1.727 [1.668–1.793] | 5.467; 5.458 [5.292–5.596] | 69.453; 69.318 [68.190–71.307] |
| Empty plugin | Native | 1.408; 1.387 [1.358–1.448] | 0.800; 0.788 [0.750–0.822] | 5.573; 5.542 [5.396–5.692] | 64.729; 64.118 [63.016–67.937] |
| Empty plugin | Wasm | 11.961; 11.974 [11.578–12.316] | 11.111; 11.136 [10.725–11.505] | 5.491; 5.518 [5.265–5.654] | 75.030; 74.844 [73.748–76.692] |

See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.
