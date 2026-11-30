# SWC Next Transform Plugin Timings

## Warm: Plugin Logic, Full Plugin Routine, and End-to-End

Timing cells show `mean; p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus mean by the number of files. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.

Warm plugin measures walking and editing ESTree in JS, traversing and mutating the host `Ast` in place in Native, or traversing and editing the full `ffi2` AST in Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and host AST validation/application where applicable. Native/Wasm reuse thread-local caches (and Wasm reuses a thread-local Wasmtime `Store` + `Instance` with direct `ffi2` writes into guest linear memory). Warm timings exclude the first Native library load, Wasm compilation, and initial instance setup.

| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 87 / 0 | — | — | 0.319; 0.298 [0.284–0.372] | 3.670 | -0.083 / 0.79× |
| Styled-components (React Boilerplate) | JS | 87 / 29 | 0.182; 0.157 [0.147–0.250] | 1.012; 0.902 [0.809–1.298] | 1.441; 1.424 [1.296–1.544] | 16.565 | +1.039 / 3.58× |
| Styled-components (React Boilerplate) | Native | 87 / 29 | 0.010; 0.008 [0.008–0.011] | 0.025; 0.021 [0.020–0.026] | 0.402; 0.395 [0.367–0.436] | 4.621 | +0.000 / 1.00× |
| Styled-components (React Boilerplate) | Wasm | 87 / 29 | 0.026; 0.024 [0.023–0.033] | 0.097; 0.089 [0.085–0.121] | 0.458; 0.434 [0.418–0.517] | 5.259 | +0.056 / 1.14× |
| Styled-components (controlled) | No plugin | 8 / 0 | — | — | 0.211; 0.205 [0.201–0.224] | 26.361 | -0.035 / 0.86× |
| Styled-components (controlled) | JS | 8 / 140 | 0.192; 0.175 [0.170–0.246] | 0.772; 0.765 [0.615–0.945] | 0.967; 0.946 [0.854–1.082] | 120.857 | +0.721 / 3.93× |
| Styled-components (controlled) | Native | 8 / 140 | 0.015; 0.013 [0.011–0.019] | 0.017; 0.014 [0.013–0.020] | 0.246; 0.238 [0.231–0.258] | 30.754 | +0.000 / 1.00× |
| Styled-components (controlled) | Wasm | 8 / 140 | 0.053; 0.050 [0.047–0.063] | 0.247; 0.232 [0.224–0.294] | 0.457; 0.452 [0.441–0.469] | 57.156 | +0.211 / 1.86× |
| React JSX attribute removal | No plugin | 95 / 0 | — | — | 0.533; 0.514 [0.497–0.590] | 5.609 | -0.108 / 0.83× |
| React JSX attribute removal | JS | 95 / 279 | 0.318; 0.293 [0.280–0.425] | 1.625; 1.542 [1.337–1.991] | 2.254; 2.226 [2.063–2.409] | 23.727 | +1.613 / 3.51× |
| React JSX attribute removal | Native | 95 / 279 | 0.035; 0.033 [0.032–0.042] | 0.050; 0.047 [0.045–0.059] | 0.641; 0.631 [0.599–0.667] | 6.751 | +0.000 / 1.00× |
| React JSX attribute removal | Wasm | 95 / 279 | 0.225; 0.215 [0.210–0.237] | 0.438; 0.414 [0.405–0.485] | 0.992; 0.972 [0.949–1.051] | 10.444 | +0.351 / 1.55× |
| `import.meta.env` replacement | No plugin | 8 / 0 | — | — | 0.208; 0.204 [0.201–0.211] | 26.049 | -0.025 / 0.89× |
| `import.meta.env` replacement | JS | 8 / 416 | 0.253; 0.234 [0.226–0.313] | 0.795; 0.758 [0.645–0.948] | 0.967; 0.958 [0.869–1.067] | 120.853 | +0.733 / 4.14× |
| `import.meta.env` replacement | Native | 8 / 416 | 0.018; 0.018 [0.017–0.022] | 0.020; 0.019 [0.018–0.025] | 0.234; 0.228 [0.222–0.249] | 29.227 | +0.000 / 1.00× |
| `import.meta.env` replacement | Wasm | 8 / 416 | 0.165; 0.158 [0.153–0.181] | 0.348; 0.325 [0.316–0.400] | 0.542; 0.534 [0.523–0.555] | 67.754 | +0.308 / 2.32× |
| Three-plugin chain | No plugin | 8 / 0 | — | — | 0.209; 0.205 [0.202–0.211] | 26.075 | -0.065 / 0.76× |
| Three-plugin chain | JS | 8 / 835 | 0.310; 0.276 [0.269–0.387] | 0.848; 0.790 [0.683–0.970] | 1.069; 1.053 [0.947–1.169] | 133.652 | +0.796 / 3.91× |
| Three-plugin chain | Native | 8 / 834 | 0.055; 0.047 [0.045–0.066] | 0.059; 0.051 [0.049–0.071] | 0.274; 0.267 [0.261–0.287] | 34.196 | +0.000 / 1.00× |
| Three-plugin chain | Wasm | 8 / 834 | 0.401; 0.370 [0.362–0.424] | 0.982; 0.910 [0.886–1.094] | 1.145; 1.129 [1.106–1.167] | 143.125 | +0.871 / 4.19× |
| Empty plugin | No plugin | 8 / 0 | — | — | 0.206; 0.203 [0.199–0.210] | 25.767 | -0.008 / 0.96× |
| Empty plugin | JS | 8 / 0 | 0.158; 0.144 [0.137–0.171] | 0.712; 0.688 [0.553–0.902] | 0.881; 0.869 [0.777–1.001] | 110.141 | +0.667 / 4.12× |
| Empty plugin | Native | 8 / 0 | 0.000; 0.000 [0.000–0.000] | 0.002; 0.002 [0.001–0.002] | 0.214; 0.210 [0.206–0.220] | 26.718 | +0.000 / 1.00× |
| Empty plugin | Wasm | 8 / 0 | 0.000; 0.000 [0.000–0.000] | 0.010; 0.009 [0.009–0.012] | 0.218; 0.215 [0.212–0.225] | 27.252 | +0.004 / 1.02× |

## Warm: Plugin Timings vs. Native

Each cell compares arithmetic means with Native as `Δms per corpus / ratio`.

| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |
| --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | +0.171 / 17.39× | +0.016 / 2.53× | +0.987 / 40.62× | +0.072 / 3.89× |
| Styled-components (controlled) | +0.177 / 12.72× | +0.038 / 3.50× | +0.755 / 46.51× | +0.231 / 14.90× |
| React JSX attribute removal | +0.283 / 8.99× | +0.190 / 6.36× | +1.575 / 32.32× | +0.388 / 8.71× |
| `import.meta.env` replacement | +0.234 / 13.70× | +0.147 / 8.95× | +0.775 / 39.68× | +0.328 / 17.39× |
| Three-plugin chain | +0.254 / 5.61× | +0.346 / 7.27× | +0.789 / 14.38× | +0.923 / 16.64× |
| Empty plugin | — | — | +0.710 / 432.34× | +0.008 / 5.97× |

The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.
Median measurement floor in instrumented processes: about 41 ns between consecutive JS clock reads; about 19 / 23 ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.

## Cold Timings

Cold end-to-end measures the first full corpus pass in a fresh Node process, including plugin lookup, loading or compilation, instantiation, and execution where applicable. The first `transformSync` call is also reported separately. Both exclude process startup, binding import, and corpus loading. The system page cache is not cleared. Timing cells show `mean; p50 [p10–p90]` in milliseconds.

| Workload | Path | Cold end-to-end (corpus) | First call | Binding import | Total child-process time |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (React Boilerplate) | No plugin | 1.236; 1.231 [1.197–1.277] | 0.382; 0.381 [0.364–0.400] | 5.576; 5.430 [5.250–6.002] | 65.575; 63.431 [61.359–70.870] |
| Styled-components (React Boilerplate) | JS | 8.359; 8.256 [8.065–8.750] | 1.685; 1.661 [1.623–1.731] | 5.492; 5.409 [5.245–5.914] | 73.496; 72.348 [69.589–77.650] |
| Styled-components (React Boilerplate) | Native | 1.813; 1.765 [1.692–1.891] | 0.821; 0.783 [0.735–0.853] | 5.487; 5.370 [5.256–5.812] | 65.558; 63.654 [61.930–69.082] |
| Styled-components (React Boilerplate) | Wasm | 30.444; 29.949 [29.689–31.508] | 29.324; 28.861 [28.603–30.367] | 5.570; 5.396 [5.192–6.378] | 94.314; 92.229 [89.319–105.670] |
| Styled-components (controlled) | No plugin | 0.841; 0.813 [0.782–0.878] | 0.404; 0.394 [0.376–0.418] | 5.719; 5.477 [5.305–5.832] | 66.422; 64.688 [61.422–68.437] |
| Styled-components (controlled) | JS | 7.596; 7.341 [7.126–7.892] | 2.046; 1.967 [1.913–2.171] | 5.549; 5.456 [5.203–5.890] | 73.176; 71.121 [67.124–77.180] |
| Styled-components (controlled) | Native | 1.326; 1.300 [1.215–1.415] | 0.831; 0.824 [0.761–0.905] | 5.591; 5.464 [5.223–5.816] | 66.581; 64.675 [60.343–68.379] |
| Styled-components (controlled) | Wasm | 30.281; 29.773 [29.308–30.882] | 29.497; 29.003 [28.554–30.030] | 5.644; 5.470 [5.295–5.835] | 95.480; 92.278 [88.763–99.148] |
| React JSX attribute removal | No plugin | 1.556; 1.523 [1.493–1.621] | 0.396; 0.380 [0.371–0.414] | 5.637; 5.484 [5.224–5.875] | 66.245; 63.638 [61.406–67.306] |
| React JSX attribute removal | JS | 11.427; 11.021 [10.729–11.857] | 1.713; 1.673 [1.615–1.833] | 5.597; 5.452 [5.261–5.886] | 77.757; 75.161 [71.749–80.096] |
| React JSX attribute removal | Native | 2.229; 2.116 [2.056–2.356] | 0.868; 0.816 [0.769–0.925] | 5.664; 5.558 [5.233–6.019] | 68.026; 65.824 [61.754–73.163] |
| React JSX attribute removal | Wasm | 38.756; 38.176 [37.728–38.910] | 36.889; 36.315 [35.945–37.085] | 5.522; 5.436 [5.222–5.751] | 103.492; 100.796 [98.472–105.765] |
| `import.meta.env` replacement | No plugin | 0.845; 0.814 [0.780–0.840] | 0.398; 0.393 [0.376–0.408] | 5.570; 5.411 [5.244–5.780] | 66.092; 64.121 [61.073–68.614] |
| `import.meta.env` replacement | JS | 7.741; 7.549 [7.225–8.011] | 1.988; 1.925 [1.861–2.025] | 5.591; 5.467 [5.210–5.893] | 72.878; 69.397 [66.753–76.799] |
| `import.meta.env` replacement | Native | 1.345; 1.296 [1.229–1.381] | 0.854; 0.822 [0.767–0.911] | 5.588; 5.425 [5.282–5.727] | 66.309; 63.754 [61.679–67.522] |
| `import.meta.env` replacement | Wasm | 40.829; 39.969 [39.349–41.079] | 39.941; 39.115 [38.527–40.227] | 5.567; 5.408 [5.271–5.991] | 105.953; 102.587 [99.422–107.706] |
| Three-plugin chain | No plugin | 0.824; 0.803 [0.784–0.857] | 0.395; 0.389 [0.375–0.411] | 5.688; 5.584 [5.237–6.033] | 66.523; 63.998 [61.469–67.963] |
| Three-plugin chain | JS | 8.592; 8.530 [8.116–8.844] | 2.257; 2.208 [2.160–2.312] | 5.668; 5.448 [5.264–5.956] | 73.046; 70.166 [68.234–76.339] |
| Three-plugin chain | Native | 1.987; 1.851 [1.782–2.160] | 1.452; 1.337 [1.281–1.619] | 5.612; 5.480 [5.202–6.142] | 66.752; 63.040 [61.904–70.034] |
| Three-plugin chain | Wasm | 105.109; 102.556 [101.113–108.896] | 103.423; 100.906 [99.498–107.158] | 5.664; 5.399 [5.198–6.336] | 172.047; 165.627 [161.273–179.979] |
| Empty plugin | No plugin | 0.809; 0.805 [0.775–0.834] | 0.392; 0.389 [0.377–0.412] | 5.490; 5.391 [5.274–5.865] | 63.674; 63.173 [60.651–67.813] |
| Empty plugin | JS | 6.677; 6.550 [6.230–6.910] | 1.781; 1.730 [1.693–1.801] | 5.534; 5.420 [5.203–5.901] | 71.144; 68.366 [66.244–73.839] |
| Empty plugin | Native | 1.152; 1.112 [1.053–1.295] | 0.705; 0.672 [0.627–0.767] | 5.506; 5.438 [5.234–5.757] | 64.892; 63.476 [60.833–70.867] |
| Empty plugin | Wasm | 15.148; 14.993 [14.773–15.647] | 14.667; 14.541 [14.323–15.122] | 5.478; 5.373 [5.187–5.840] | 78.053; 76.915 [74.248–82.590] |

See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.
