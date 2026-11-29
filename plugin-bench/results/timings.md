# SWC Next Transform Plugin Timings

## Warm: Plugin Logic, Full Plugin Routine, and End-to-End

Timing cells show `p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus p50 by the number of files; it does not report per-file percentiles. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.

Warm plugin measures walking and editing ESTree in JS, or scanning the AST projection and building an edit buffer in Native/Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and updates to the host AST. Native/Wasm include cache lookups, and Wasm still creates a fresh instance on each pass. Warm timings exclude the first Native library load and Wasm compilation.

| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 87 / 0 | — | — | 0.321 [0.294–0.373] | 3.684 | -0.180 / 0.64× |
| Styled-components (React Boilerplate) | JS | 87 / 29 | 0.160 [0.147–0.173] | 0.915 [0.823–1.034] | 1.459 [1.339–1.613] | 16.767 | +0.958 / 2.91× |
| Styled-components (React Boilerplate) | Native | 87 / 29 | 0.015 [0.014–0.016] | 0.123 [0.117–0.130] | 0.501 [0.464–0.546] | 5.755 | +0.000 / 1.00× |
| Styled-components (React Boilerplate) | Wasm | 87 / 29 | 0.136 [0.132–0.140] | 1.711 [1.635–1.784] | 2.099 [2.014–2.185] | 24.132 | +1.599 / 4.19× |
| Styled-components (controlled) | No plugin | 8 / 0 | — | — | 0.209 [0.201–0.223] | 26.084 | -0.156 / 0.57× |
| Styled-components (controlled) | JS | 8 / 140 | 0.178 [0.172–0.189] | 0.701 [0.617–0.845] | 0.979 [0.880–1.131] | 122.426 | +0.614 / 2.68× |
| Styled-components (controlled) | Native | 8 / 140 | 0.013 [0.012–0.014] | 0.136 [0.130–0.149] | 0.365 [0.352–0.391] | 45.627 | +0.000 / 1.00× |
| Styled-components (controlled) | Wasm | 8 / 140 | 0.162 [0.160–0.170] | 0.530 [0.505–0.563] | 0.753 [0.724–0.798] | 94.126 | +0.388 / 2.06× |
| React JSX attribute removal | No plugin | 95 / 0 | — | — | 0.544 [0.515–0.591] | 5.726 | -0.307 / 0.64× |
| React JSX attribute removal | JS | 95 / 279 | 0.294 [0.284–0.314] | 1.505 [1.362–1.690] | 2.302 [2.106–2.467] | 24.235 | +1.452 / 2.71× |
| React JSX attribute removal | Native | 95 / 279 | 0.014 [0.013–0.015] | 0.250 [0.237–0.268] | 0.851 [0.793–0.900] | 8.956 | +0.000 / 1.00× |
| React JSX attribute removal | Wasm | 95 / 279 | 0.071 [0.068–0.076] | 1.981 [1.911–2.076] | 2.615 [2.531–2.727] | 27.521 | +1.764 / 3.07× |
| `import.meta.env` replacement | No plugin | 8 / 0 | — | — | 0.208 [0.201–0.219] | 25.967 | -0.136 / 0.60× |
| `import.meta.env` replacement | JS | 8 / 416 | 0.239 [0.231–0.246] | 0.737 [0.644–0.862] | 0.957 [0.874–1.096] | 119.646 | +0.613 / 2.78× |
| `import.meta.env` replacement | Native | 8 / 416 | 0.015 [0.014–0.016] | 0.129 [0.121–0.142] | 0.344 [0.328–0.367] | 42.996 | +0.000 / 1.00× |
| `import.meta.env` replacement | Wasm | 8 / 416 | 0.058 [0.056–0.061] | 0.412 [0.397–0.437] | 0.631 [0.599–0.673] | 78.891 | +0.287 / 1.83× |
| Three-plugin chain | No plugin | 8 / 0 | — | — | 0.207 [0.201–0.219] | 25.815 | -0.406 / 0.34× |
| Three-plugin chain | JS | 8 / 835 | 0.282 [0.272–0.294] | 0.772 [0.681–0.866] | 1.047 [0.956–1.147] | 130.883 | +0.435 / 1.71× |
| Three-plugin chain | Native | 8 / 834 | 0.034 [0.032–0.036] | 0.389 [0.376–0.411] | 0.612 [0.590–0.641] | 76.529 | +0.000 / 1.00× |
| Three-plugin chain | Wasm | 8 / 834 | 0.241 [0.237–0.249] | 1.264 [1.220–1.322] | 1.475 [1.423–1.548] | 184.397 | +0.863 / 2.41× |
| Empty plugin | No plugin | 8 / 0 | — | — | 0.206 [0.201–0.219] | 25.780 | -0.106 / 0.66× |
| Empty plugin | JS | 8 / 0 | 0.145 [0.139–0.153] | 0.637 [0.557–0.763] | 0.872 [0.779–0.997] | 108.970 | +0.560 / 2.79× |
| Empty plugin | Native | 8 / 0 | 0.000 [0.000–0.000] | 0.099 [0.096–0.107] | 0.312 [0.302–0.331] | 39.000 | +0.000 / 1.00× |
| Empty plugin | Wasm | 8 / 0 | 0.005 [0.004–0.006] | 0.344 [0.327–0.368] | 0.553 [0.526–0.581] | 69.144 | +0.241 / 1.77× |

## Warm: Plugin Timings vs. Native

Each cell compares p50 with Native as `Δms per corpus / ratio`.

| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |
| --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | +0.145 / 10.69× | +0.121 / 9.12× | +0.792 / 7.45× | +1.588 / 13.94× |
| Styled-components (controlled) | +0.165 / 13.74× | +0.150 / 12.52× | +0.565 / 5.16× | +0.394 / 3.90× |
| React JSX attribute removal | +0.280 / 21.50× | +0.058 / 5.23× | +1.255 / 6.02× | +1.731 / 7.92× |
| `import.meta.env` replacement | +0.224 / 16.25× | +0.044 / 3.96× | +0.608 / 5.72× | +0.283 / 3.20× |
| Three-plugin chain | +0.248 / 8.33× | +0.207 / 7.11× | +0.383 / 1.98× | +0.875 / 3.25× |
| Empty plugin | — | — | +0.537 / 6.40× | +0.245 / 3.46× |

The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.
Median measurement floor in instrumented processes: about 41 ns between consecutive JS clock reads; about 19 / 568 ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.

## Cold: First `transformSync` Call and First Corpus Run

Each run starts a new Node process. The first call includes plugin lookup, loading or compilation, instantiation, and execution where applicable. The first-call and corpus columns exclude process startup, binding import, and corpus loading. Binding import and total child-process time are reported separately. The system page cache is not cleared. All timings are in milliseconds.

| Workload | Path | First call | First corpus run | Binding import | Total child-process time |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 0.373 [0.369–0.400] | 1.227 [1.211–1.335] | 5.651 [5.447–5.768] | 64.788 [64.380–65.875] |
| Styled-components (React Boilerplate) | JS | 1.713 [1.664–1.804] | 8.370 [8.261–8.580] | 5.517 [5.481–5.713] | 74.413 [73.186–75.249] |
| Styled-components (React Boilerplate) | Native | 0.799 [0.773–0.828] | 1.949 [1.866–1.977] | 5.589 [5.369–5.795] | 65.932 [64.982–67.750] |
| Styled-components (React Boilerplate) | Wasm | 15.926 [15.841–16.071] | 18.659 [18.521–18.821] | 5.593 [5.453–5.709] | 82.487 [82.055–84.119] |
| Styled-components (controlled) | No plugin | 0.394 [0.375–0.420] | 0.808 [0.778–0.851] | 5.577 [5.378–5.696] | 63.850 [62.949–65.434] |
| Styled-components (controlled) | JS | 1.997 [1.984–2.037] | 7.520 [7.285–7.606] | 5.494 [5.346–5.683] | 70.625 [69.993–71.888] |
| Styled-components (controlled) | Native | 0.792 [0.763–0.873] | 1.442 [1.388–1.564] | 5.595 [5.402–5.818] | 64.680 [64.419–65.213] |
| Styled-components (controlled) | Wasm | 15.817 [15.500–16.085] | 16.794 [16.519–17.126] | 5.510 [5.401–5.607] | 80.240 [79.717–81.002] |
| React JSX attribute removal | No plugin | 0.389 [0.378–0.411] | 1.565 [1.521–1.590] | 5.471 [5.391–5.730] | 66.060 [64.507–67.749] |
| React JSX attribute removal | JS | 1.692 [1.680–1.740] | 11.345 [11.290–11.627] | 5.388 [5.347–5.607] | 75.901 [75.079–76.797] |
| React JSX attribute removal | Native | 0.793 [0.786–0.817] | 2.375 [2.325–2.416] | 5.612 [5.436–5.828] | 66.322 [65.795–67.426] |
| React JSX attribute removal | Wasm | 11.971 [11.796–12.123] | 15.209 [15.084–15.363] | 5.611 [5.329–5.746] | 78.907 [78.104–79.947] |
| `import.meta.env` replacement | No plugin | 0.401 [0.383–0.414] | 0.849 [0.811–0.882] | 5.568 [5.463–5.685] | 63.655 [63.289–67.663] |
| `import.meta.env` replacement | JS | 1.953 [1.880–2.026] | 7.690 [7.584–7.881] | 5.604 [5.439–6.120] | 71.374 [70.611–74.570] |
| `import.meta.env` replacement | Native | 0.821 [0.803–0.902] | 1.465 [1.425–1.545] | 5.527 [5.500–5.731] | 65.057 [64.412–66.745] |
| `import.meta.env` replacement | Wasm | 12.842 [12.717–13.185] | 13.768 [13.629–14.104] | 5.559 [5.346–5.640] | 77.436 [76.309–78.105] |
| Three-plugin chain | No plugin | 0.399 [0.382–0.411] | 0.821 [0.809–0.863] | 5.506 [5.401–5.566] | 64.602 [63.995–65.409] |
| Three-plugin chain | JS | 2.184 [2.143–2.301] | 8.588 [8.415–8.666] | 5.471 [5.404–5.633] | 71.682 [70.801–72.458] |
| Three-plugin chain | Native | 1.388 [1.310–1.519] | 2.388 [2.273–2.492] | 5.517 [5.375–5.734] | 65.495 [64.732–67.867] |
| Three-plugin chain | Wasm | 36.991 [36.529–37.279] | 38.782 [38.337–39.142] | 5.485 [5.288–5.643] | 102.060 [101.366–104.153] |
| Empty plugin | No plugin | 0.400 [0.384–0.412] | 0.841 [0.800–0.887] | 5.511 [5.371–5.650] | 64.171 [63.514–65.626] |
| Empty plugin | JS | 1.723 [1.699–1.738] | 6.653 [6.550–6.840] | 5.477 [5.364–5.614] | 70.407 [69.496–71.502] |
| Empty plugin | Native | 0.825 [0.779–1.146] | 1.425 [1.394–1.782] | 5.612 [5.436–5.679] | 64.845 [64.423–65.400] |
| Empty plugin | Wasm | 11.160 [10.813–11.553] | 11.986 [11.701–12.460] | 5.571 [5.394–5.655] | 74.650 [74.109–76.578] |

See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.
