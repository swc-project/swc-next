# SWC Next Transform Plugin Timings

## Warm: Plugin Logic, Full Plugin Routine, and End-to-End

Timing cells show `mean; p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus mean by the number of files. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.

Warm plugin measures walking and editing ESTree in JS, traversing and mutating the host `Ast` in place in Native, or traversing and editing the full `ffi2` AST in Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and host AST validation/application where applicable. Native/Wasm reuse thread-local caches (and Wasm reuses a thread-local Wasmtime `Store` + `Instance` with direct `ffi2` writes into guest linear memory). Warm timings exclude the first Native library load, Wasm compilation, and initial instance setup.

| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Styled-components (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 127.342; 126.127 [121.811–137.520] | 5.273 | -21.025 / 0.86× |
| Styled-components (react-dashboard 24k) | JS | 24148 / 3000 | 54.187; 53.542 [52.726–55.916] | 265.138; 262.097 [256.251–268.225] | 471.153; 455.891 [446.888–500.971] | 19.511 | +322.786 / 3.18× |
| Styled-components (react-dashboard 24k) | Native | 24148 / 3000 | 1.302; 1.298 [1.265–1.334] | 4.613; 4.595 [4.524–4.697] | 148.367; 139.817 [136.550–171.079] | 6.144 | +0.000 / 1.00× |
| Styled-components (react-dashboard 24k) | Wasm | 24148 / 3000 | 4.419; 4.317 [4.277–4.666] | 21.757; 21.338 [21.157–22.984] | 164.135; 158.703 [155.711–186.715] | 6.797 | +15.769 / 1.11× |
| React JSX attribute removal (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 124.586; 122.587 [120.107–135.062] | 5.159 | -21.747 / 0.85× |
| React JSX attribute removal (react-dashboard 24k) | JS | 24148 / 6060 | 53.030; 50.368 [49.474–57.521] | 269.858; 255.193 [253.030–291.360] | 446.248; 439.489 [432.112–468.653] | 18.480 | +299.915 / 3.05× |
| React JSX attribute removal (react-dashboard 24k) | Native | 24148 / 6060 | 6.237; 5.695 [5.553–7.242] | 9.701; 9.009 [8.841–10.951] | 146.333; 145.711 [144.507–149.017] | 6.060 | +0.000 / 1.00× |
| React JSX attribute removal (react-dashboard 24k) | Wasm | 24148 / 6060 | 34.866; 33.505 [33.307–35.253] | 64.551; 61.420 [61.094–65.159] | 204.538; 203.255 [201.130–208.563] | 8.470 | +58.206 / 1.40× |
| `import.meta.env` replacement (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 124.624; 123.356 [122.532–127.166] | 5.161 | -23.576 / 0.84× |
| `import.meta.env` replacement (react-dashboard 24k) | JS | 24148 / 6120 | 61.998; 58.364 [56.616–63.080] | 288.891; 267.949 [259.754–318.798] | 457.412; 449.069 [443.650–454.221] | 18.942 | +309.212 / 3.09× |
| `import.meta.env` replacement (react-dashboard 24k) | Native | 24148 / 6120 | 6.338; 5.734 [5.581–6.551] | 9.873; 9.071 [8.898–10.121] | 148.200; 145.831 [144.692–152.373] | 6.137 | +0.000 / 1.00× |
| `import.meta.env` replacement (react-dashboard 24k) | Wasm | 24148 / 6120 | 34.879; 34.528 [34.098–35.799] | 49.132; 48.513 [47.714–51.534] | 191.929; 188.887 [185.764–194.740] | 7.948 | +43.729 / 1.30× |
| Three-plugin chain (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 139.246; 127.055 [125.558–166.184] | 5.766 | -42.216 / 0.77× |
| Three-plugin chain (react-dashboard 24k) | JS | 24148 / 15180 | 70.247; 70.755 [68.310–72.513] | 285.102; 285.435 [278.204–292.496] | 566.698; 550.750 [537.563–612.433] | 23.468 | +385.236 / 3.12× |
| Three-plugin chain (react-dashboard 24k) | Native | 24148 / 15180 | 14.628; 14.303 [14.084–14.771] | 23.628; 23.237 [22.900–23.948] | 181.461; 177.139 [173.735–194.081] | 7.515 | +0.000 / 1.00× |
| Three-plugin chain (react-dashboard 24k) | Wasm | 24148 / 15180 | 77.970; 76.742 [75.933–81.460] | 140.381; 139.138 [136.141–147.353] | 314.976; 303.070 [294.956–325.686] | 13.044 | +133.515 / 1.74× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 130.669; 122.395 [119.290–144.824] | 5.411 | -49.397 / 0.73× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | JS | 24148 / 0 | 64.817; 64.492 [62.604–66.271] | 274.321; 273.874 [266.325–281.714] | 583.228; 533.544 [518.562–636.175] | 24.152 | +403.161 / 3.24× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Native | 24148 / 0 | 12.767; 12.588 [12.418–13.124] | 21.712; 21.393 [21.211–22.364] | 180.066; 167.496 [164.868–185.917] | 7.457 | +0.000 / 1.00× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Wasm | 24148 / 0 | 64.768; 64.492 [63.814–66.283] | 92.282; 91.837 [91.212–94.260] | 262.973; 255.526 [241.527–261.797] | 10.890 | +82.907 / 1.46× |
| Empty plugin (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 124.041; 120.965 [119.552–133.021] | 5.137 | -13.090 / 0.90× |
| Empty plugin (react-dashboard 24k) | JS | 24148 / 0 | 49.852; 46.618 [45.985–57.366] | 273.961; 252.321 [247.359–347.633] | 484.402; 427.843 [417.362–581.536] | 20.060 | +347.272 / 3.53× |
| Empty plugin (react-dashboard 24k) | Native | 24148 / 0 | 0.460; 0.457 [0.451–0.470] | 3.803; 3.718 [3.680–3.764] | 137.131; 135.011 [132.882–140.745] | 5.679 | +0.000 / 1.00× |
| Empty plugin (react-dashboard 24k) | Wasm | 24148 / 0 | 0.533; 0.532 [0.523–0.543] | 9.488; 9.337 [9.262–10.031] | 143.757; 142.282 [140.081–148.664] | 5.953 | +6.626 / 1.05× |

## Warm: Plugin Timings vs. Native

Each cell compares arithmetic means with Native as `Δms per corpus / ratio`.

| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |
| --- | ---: | ---: | ---: | ---: |
| Styled-components (react-dashboard 24k) | +52.885 / 41.61× | +3.116 / 3.39× | +260.524 / 57.47× | +17.144 / 4.72× |
| React JSX attribute removal (react-dashboard 24k) | +46.794 / 8.50× | +28.629 / 5.59× | +260.157 / 27.82× | +54.850 / 6.65× |
| `import.meta.env` replacement (react-dashboard 24k) | +55.659 / 9.78× | +28.541 / 5.50× | +279.018 / 29.26× | +39.258 / 4.98× |
| Three-plugin chain (react-dashboard 24k) | +55.619 / 4.80× | +63.342 / 5.33× | +261.474 / 12.07× | +116.753 / 5.94× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | +52.050 / 5.08× | +52.001 / 5.07× | +252.609 / 12.63× | +70.569 / 4.25× |
| Empty plugin (react-dashboard 24k) | — | — | +270.158 / 72.04× | +5.685 / 2.49× |

The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.
Median measurement floor in instrumented processes: about 41 ns between consecutive JS clock reads; about 19 / 22 ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.

## Cold Timings

Cold end-to-end measures the first full corpus pass in a fresh Node process, including plugin lookup, loading or compilation, instantiation, and execution where applicable. The first `transformSync` call is also reported separately. Both exclude process startup, binding import, and corpus loading. The system page cache is not cleared. Timing cells show `mean; p50 [p10–p90]` in milliseconds.

| Workload | Path | Cold end-to-end (corpus) | First call | Binding import | Total child-process time |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (react-dashboard 24k) | No plugin | 134.005; 133.088 [130.805–137.644] | 0.486; 0.482 [0.459–0.518] | 6.609; 5.652 [5.589–8.210] | 1622.537; 1242.868 [1228.501–2396.279] |
| Styled-components (react-dashboard 24k) | JS | 521.911; 507.883 [497.268–554.407] | 2.282; 2.276 [2.265–2.304] | 5.837; 5.714 [5.557–6.221] | 1644.746; 1628.933 [1609.911–1691.207] |
| Styled-components (react-dashboard 24k) | Native | 154.930; 153.602 [146.739–164.953] | 1.996; 1.065 [1.006–3.908] | 6.473; 5.991 [5.722–7.712] | 1289.820; 1270.644 [1234.536–1356.286] |
| Styled-components (react-dashboard 24k) | Wasm | 195.695; 195.456 [192.003–199.601] | 29.401; 28.828 [28.512–30.776] | 6.150; 5.578 [5.546–7.291] | 1296.193; 1294.973 [1271.689–1324.200] |
| React JSX attribute removal (react-dashboard 24k) | No plugin | 133.705; 133.076 [132.287–135.622] | 0.480; 0.481 [0.471–0.487] | 5.826; 5.726 [5.694–6.040] | 1196.072; 1230.097 [1129.221–1244.943] |
| React JSX attribute removal (react-dashboard 24k) | JS | 492.006; 483.916 [475.355–513.973] | 2.281; 2.256 [2.212–2.371] | 6.119; 5.776 [5.650–6.805] | 1635.104; 1654.657 [1569.017–1696.380] |
| React JSX attribute removal (react-dashboard 24k) | Native | 159.974; 158.026 [156.408–165.090] | 1.474; 1.124 [1.048–2.068] | 5.895; 5.816 [5.780–6.057] | 1266.441; 1247.453 [1189.423–1355.922] |
| React JSX attribute removal (react-dashboard 24k) | Wasm | 251.634; 248.037 [246.424–259.300] | 37.433; 37.840 [35.986–38.830] | 6.076; 6.132 [5.935–6.193] | 1320.268; 1345.236 [1202.734–1430.311] |
| `import.meta.env` replacement (react-dashboard 24k) | No plugin | 133.620; 133.347 [131.413–136.355] | 0.469; 0.467 [0.453–0.488] | 5.833; 5.792 [5.687–6.021] | 1224.683; 1230.195 [1190.447–1252.021] |
| `import.meta.env` replacement (react-dashboard 24k) | JS | 493.212; 494.601 [484.359–501.773] | 2.243; 2.221 [2.183–2.314] | 5.796; 5.803 [5.606–5.978] | 1571.660; 1569.221 [1534.321–1610.207] |
| `import.meta.env` replacement (react-dashboard 24k) | Native | 157.091; 155.761 [154.393–160.750] | 2.481; 1.836 [1.068–4.626] | 5.993; 6.022 [5.855–6.102] | 1270.970; 1268.330 [1238.427–1301.163] |
| `import.meta.env` replacement (react-dashboard 24k) | Wasm | 241.410; 238.793 [235.176–250.627] | 41.660; 43.318 [38.884–43.567] | 5.810; 5.729 [5.640–6.069] | 1362.742; 1354.119 [1343.391–1387.608] |
| Three-plugin chain (react-dashboard 24k) | No plugin | 139.345; 136.703 [135.799–144.289] | 0.465; 0.462 [0.457–0.478] | 6.221; 6.243 [5.669–6.780] | 1246.164; 1266.064 [1201.848–1271.949] |
| Three-plugin chain (react-dashboard 24k) | JS | 645.866; 597.230 [590.766–749.945] | 2.501; 2.424 [2.408–2.670] | 5.830; 5.614 [5.552–6.253] | 1762.556; 1703.379 [1698.473–1885.071] |
| Three-plugin chain (react-dashboard 24k) | Native | 190.361; 187.508 [184.923–197.544] | 1.913; 1.681 [1.636–2.426] | 7.022; 6.122 [5.636–9.361] | 1684.496; 1299.972 [1275.397–2463.357] |
| Three-plugin chain (react-dashboard 24k) | Wasm | 411.767; 406.324 [399.428–429.639] | 101.150; 100.005 [99.320–103.987] | 5.990; 5.877 [5.597–6.518] | 1525.826; 1532.392 [1503.735–1545.474] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | No plugin | 130.754; 129.966 [129.108–132.688] | 0.480; 0.479 [0.456–0.503] | 6.258; 6.098 [5.805–6.838] | 1287.974; 1258.415 [1247.913–1358.431] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | JS | 582.112; 580.283 [569.578–597.173] | 2.494; 2.468 [2.440–2.574] | 5.885; 5.789 [5.653–6.199] | 1744.993; 1699.168 [1667.756–1862.761] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Native | 176.431; 175.608 [174.269–179.235] | 2.682; 1.670 [1.571–4.813] | 5.813; 5.779 [5.549–6.141] | 1287.977; 1279.601 [1264.052–1319.952] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Wasm | 351.077; 345.466 [342.940–363.846] | 102.487; 100.492 [99.489–107.227] | 5.919; 5.661 [5.616–6.444] | 1931.983; 1504.011 [1473.620–2802.619] |
| Empty plugin (react-dashboard 24k) | No plugin | 131.141; 131.300 [128.721–133.446] | 0.493; 0.483 [0.474–0.523] | 6.067; 6.078 [5.609–6.556] | 1717.088; 1317.175 [1236.468–2604.858] |
| Empty plugin (react-dashboard 24k) | JS | 466.322; 462.864 [459.359–476.470] | 2.160; 2.167 [2.103–2.219] | 6.272; 6.057 [5.747–6.900] | 1641.453; 1593.845 [1558.196–1771.456] |
| Empty plugin (react-dashboard 24k) | Native | 143.431; 141.830 [140.680–147.186] | 3.152; 1.524 [1.082–6.022] | 5.655; 5.650 [5.480–5.828] | 1248.565; 1250.547 [1237.740–1257.358] |
| Empty plugin (react-dashboard 24k) | Wasm | 166.145; 163.222 [162.588–172.076] | 15.615; 14.962 [14.770–16.884] | 5.711; 5.639 [5.487–6.008] | 1304.750; 1284.517 [1266.837–1354.537] |

See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.
