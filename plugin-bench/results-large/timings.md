# SWC Next Transform Plugin Timings

## Warm: Plugin Logic, Full Plugin Routine, and End-to-End

Timing cells show `mean; p50 [p10–p90]` in **milliseconds per corpus**. The per-file column divides the corpus mean by the number of files. Warm plugin and Warm plugin routine use the instrumented build. End-to-end uses the uninstrumented build.

Warm plugin measures walking and editing ESTree in JS, traversing and mutating the host `Ast` in place in Native, or traversing and editing the full `ffi2` AST in Wasm. Warm plugin routine also includes input preparation, transfers across the plugin boundary, and host AST validation/application where applicable. Native/Wasm include cache lookups, and Wasm instantiates a fresh pooled instance on each pass. Warm timings exclude the first Native library load and Wasm compilation.

| Workload | Path | Files / edits | Warm plugin | Warm plugin routine | End-to-end | End-to-end μs/file | End-to-end vs. Native (Δms / ratio) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Styled-components (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 127.083; 119.538 [119.051–123.773] | 5.263 | -7.885 / 0.94× |
| Styled-components (react-dashboard 24k) | JS | 24148 / 3000 | 51.950; 51.798 [50.752–53.162] | 250.954; 251.209 [245.907–255.160] | 460.619; 430.159 [425.832–448.822] | 19.075 | +325.651 / 3.41× |
| Styled-components (react-dashboard 24k) | Native | 24148 / 3000 | 1.268; 1.265 [1.239–1.308] | 4.553; 4.567 [4.451–4.629] | 134.968; 134.148 [132.684–138.039] | 5.589 | +0.000 / 1.00× |
| Styled-components (react-dashboard 24k) | Wasm | 24148 / 3000 | 4.788; 4.709 [4.574–5.010] | 225.393; 217.678 [212.231–233.829] | 377.986; 364.813 [357.540–406.394] | 15.653 | +243.019 / 2.80× |
| React JSX attribute removal (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 126.151; 118.285 [117.052–123.655] | 5.224 | -21.954 / 0.85× |
| React JSX attribute removal (react-dashboard 24k) | JS | 24148 / 6060 | 48.757; 48.307 [47.879–49.669] | 245.600; 244.272 [241.416–248.472] | 416.161; 414.955 [410.252–418.670] | 17.234 | +268.056 / 2.81× |
| React JSX attribute removal (react-dashboard 24k) | Native | 24148 / 6060 | 5.798; 5.896 [5.419–6.027] | 9.114; 9.182 [8.751–9.391] | 148.105; 140.271 [138.809–141.591] | 6.133 | +0.000 / 1.00× |
| React JSX attribute removal (react-dashboard 24k) | Wasm | 24148 / 6060 | 33.641; 33.422 [32.971–34.551] | 265.873; 259.971 [253.823–281.452] | 439.526; 407.719 [400.037–447.161] | 18.201 | +291.421 / 2.97× |
| `import.meta.env` replacement (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 119.435; 119.524 [117.610–120.774] | 4.946 | -21.195 / 0.85× |
| `import.meta.env` replacement (react-dashboard 24k) | JS | 24148 / 6120 | 55.840; 55.582 [54.727–57.279] | 254.797; 253.666 [250.954–261.785] | 431.018; 427.760 [423.253–434.226] | 17.849 | +290.388 / 3.06× |
| `import.meta.env` replacement (react-dashboard 24k) | Native | 24148 / 6120 | 5.539; 5.528 [5.474–5.615] | 8.814; 8.778 [8.727–8.931] | 140.630; 140.367 [138.493–143.202] | 5.824 | +0.000 / 1.00× |
| `import.meta.env` replacement (react-dashboard 24k) | Wasm | 24148 / 6120 | 33.553; 33.140 [32.667–34.790] | 248.149; 243.079 [235.413–264.597] | 392.732; 388.984 [382.762–403.214] | 16.264 | +252.102 / 2.79× |
| Three-plugin chain (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 124.100; 123.980 [123.177–125.071] | 5.139 | -45.256 / 0.73× |
| Three-plugin chain (react-dashboard 24k) | JS | 24148 / 15180 | 66.917; 66.714 [66.226–67.576] | 269.054; 268.281 [266.289–270.767] | 547.416; 523.684 [518.899–530.871] | 22.669 | +378.061 / 3.23× |
| Three-plugin chain (react-dashboard 24k) | Native | 24148 / 15180 | 14.038; 14.045 [13.687–14.285] | 22.794; 22.753 [22.439–22.995] | 169.356; 169.433 [168.377–170.271] | 7.013 | +0.000 / 1.00× |
| Three-plugin chain (react-dashboard 24k) | Wasm | 24148 / 15180 | 76.282; 75.768 [75.301–76.998] | 704.993; 691.186 [683.921–729.619] | 877.115; 860.840 [851.759–902.310] | 36.322 | +707.759 / 5.18× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 117.963; 117.368 [116.067–118.589] | 4.885 | -67.122 / 0.64× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | JS | 24148 / 0 | 61.768; 61.418 [61.018–62.541] | 258.933; 259.063 [254.417–261.349] | 519.911; 503.624 [500.680–515.356] | 21.530 | +334.825 / 2.81× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Native | 24148 / 0 | 12.393; 12.402 [12.053–12.675] | 21.081; 21.015 [20.790–21.440] | 185.086; 161.906 [160.224–244.665] | 7.665 | +0.000 / 1.00× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Wasm | 24148 / 0 | 64.726; 63.183 [62.760–65.339] | 674.867; 638.258 [630.727–692.332] | 920.751; 807.284 [785.816–1357.653] | 38.129 | +735.665 / 4.97× |
| Empty plugin (react-dashboard 24k) | No plugin | 24148 / 0 | — | — | 117.321; 116.966 [116.001–118.951] | 4.858 | -13.454 / 0.90× |
| Empty plugin (react-dashboard 24k) | JS | 24148 / 0 | 49.302; 45.516 [44.512–47.493] | 261.604; 241.828 [237.519–249.478] | 403.973; 403.020 [400.144–409.431] | 16.729 | +273.198 / 3.09× |
| Empty plugin (react-dashboard 24k) | Native | 24148 / 0 | 0.446; 0.442 [0.435–0.459] | 3.739; 3.647 [3.596–4.156] | 130.775; 130.241 [128.802–133.854] | 5.416 | +0.000 / 1.00× |
| Empty plugin (react-dashboard 24k) | Wasm | 24148 / 0 | 0.524; 0.519 [0.505–0.556] | 209.273; 200.794 [198.870–231.136] | 349.155; 347.982 [338.961–361.814] | 14.459 | +218.380 / 2.67× |

## Warm: Plugin Timings vs. Native

Each cell compares arithmetic means with Native as `Δms per corpus / ratio`.

| Workload | JS Warm plugin | Wasm Warm plugin | JS Warm plugin routine | Wasm Warm plugin routine |
| --- | ---: | ---: | ---: | ---: |
| Styled-components (react-dashboard 24k) | +50.682 / 40.98× | +3.520 / 3.78× | +246.401 / 55.12× | +220.840 / 49.50× |
| React JSX attribute removal (react-dashboard 24k) | +42.959 / 8.41× | +27.842 / 5.80× | +236.486 / 26.95× | +256.759 / 29.17× |
| `import.meta.env` replacement (react-dashboard 24k) | +50.301 / 10.08× | +28.014 / 6.06× | +245.983 / 28.91× | +239.334 / 28.15× |
| Three-plugin chain (react-dashboard 24k) | +52.879 / 4.77× | +62.244 / 5.43× | +246.259 / 11.80× | +682.199 / 30.93× |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | +49.375 / 4.98× | +52.332 / 5.22× | +237.852 / 12.28× | +653.786 / 32.01× |
| Empty plugin (react-dashboard 24k) | — | — | +257.864 / 69.96× | +205.533 / 55.97× |

The Native empty plugin's Warm plugin timing is near the measurement floor, so the table omits comparisons for that metric. Empty plugins do different amounts of work: JS still traverses ESTree, while Native/Wasm do not scan the projection. Raw timings remain in the JSON results.
Median measurement floor in instrumented processes: about 41 ns between consecutive JS clock reads; about 19 / 22 ns per file for the Native/Wasm empty Warm plugin timings, including minimal ABI and view operations. These values are not subtracted from other results.

## Cold Timings

Cold end-to-end measures the first full corpus pass in a fresh Node process, including plugin lookup, loading or compilation, instantiation, and execution where applicable. The first `transformSync` call is also reported separately. Both exclude process startup, binding import, and corpus loading. The system page cache is not cleared. Timing cells show `mean; p50 [p10–p90]` in milliseconds.

| Workload | Path | Cold end-to-end (corpus) | First call | Binding import | Total child-process time |
| --- | --- | ---: | ---: | ---: | ---: |
| Styled-components (react-dashboard 24k) | No plugin | 130.079; 129.806 [128.497–131.938] | 0.458; 0.453 [0.435–0.485] | 5.880; 5.483 [5.360–6.797] | 1597.779; 1196.525 [1190.939–2388.279] |
| Styled-components (react-dashboard 24k) | JS | 493.604; 490.713 [488.527–500.233] | 2.244; 2.245 [2.192–2.293] | 5.520; 5.507 [5.489–5.555] | 1551.763; 1560.533 [1530.652–1564.994] |
| Styled-components (react-dashboard 24k) | Native | 146.607; 145.414 [144.355–149.494] | 2.062; 1.024 [0.991–4.173] | 5.471; 5.434 [5.428–5.543] | 1212.671; 1215.050 [1206.182–1217.814] |
| Styled-components (react-dashboard 24k) | Wasm | 402.328; 399.829 [397.502–408.902] | 28.681; 28.205 [28.028–29.790] | 5.522; 5.516 [5.451–5.598] | 1468.151; 1465.698 [1463.184–1475.469] |
| React JSX attribute removal (react-dashboard 24k) | No plugin | 129.724; 129.731 [128.683–130.764] | 0.453; 0.451 [0.438–0.468] | 5.684; 5.577 [5.526–5.896] | 1181.155; 1187.917 [1151.908–1201.484] |
| React JSX attribute removal (react-dashboard 24k) | JS | 467.570; 467.777 [464.572–470.482] | 2.176; 2.169 [2.141–2.209] | 5.525; 5.498 [5.491–5.573] | 1531.682; 1528.220 [1512.912–1552.121] |
| React JSX attribute removal (react-dashboard 24k) | Native | 153.795; 153.994 [153.121–154.351] | 1.708; 1.037 [1.009–3.026] | 5.588; 5.509 [5.464–5.764] | 1590.030; 1178.614 [1105.706–2485.244] |
| React JSX attribute removal (react-dashboard 24k) | Wasm | 463.276; 466.651 [452.013–471.976] | 35.889; 35.885 [35.582–36.200] | 5.585; 5.623 [5.481–5.651] | 1924.949; 1484.569 [1440.585–2844.769] |
| `import.meta.env` replacement (react-dashboard 24k) | No plugin | 129.868; 130.203 [128.971–130.478] | 0.465; 0.459 [0.428–0.511] | 6.010; 5.594 [5.544–6.687] | 1321.823; 1231.254 [1198.175–1528.112] |
| `import.meta.env` replacement (react-dashboard 24k) | JS | 475.595; 477.333 [471.878–478.212] | 2.123; 2.126 [2.087–2.161] | 5.459; 5.458 [5.413–5.508] | 1547.935; 1551.624 [1520.248–1573.445] |
| `import.meta.env` replacement (react-dashboard 24k) | Native | 154.403; 152.337 [151.595–159.150] | 1.967; 0.996 [0.947–3.966] | 5.491; 5.511 [5.438–5.527] | 1224.567; 1225.835 [1217.700–1230.973] |
| `import.meta.env` replacement (react-dashboard 24k) | Wasm | 447.603; 439.990 [434.864–466.806] | 38.421; 38.262 [37.997–38.983] | 5.844; 5.530 [5.466–6.499] | 2008.465; 1544.100 [1501.960–2916.782] |
| Three-plugin chain (react-dashboard 24k) | No plugin | 135.852; 134.374 [133.256–139.294] | 0.440; 0.440 [0.430–0.450] | 5.700; 5.562 [5.480–6.002] | 1192.669; 1200.776 [1167.954–1209.687] |
| Three-plugin chain (react-dashboard 24k) | JS | 594.186; 590.143 [585.531–604.734] | 2.464; 2.430 [2.384–2.575] | 5.626; 5.483 [5.472–5.862] | 1644.667; 1656.837 [1620.317–1661.484] |
| Three-plugin chain (react-dashboard 24k) | Native | 186.060; 184.602 [182.640–191.091] | 2.152; 1.553 [1.543–3.296] | 5.700; 5.533 [5.436–6.091] | 1243.534; 1248.930 [1222.656–1260.223] |
| Three-plugin chain (react-dashboard 24k) | Wasm | 971.572; 966.071 [963.651–983.656] | 98.190; 97.413 [97.180–99.993] | 5.711; 5.513 [5.423–6.118] | 2044.362; 2044.101 [2035.658–2054.214] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | No plugin | 126.995; 126.915 [126.671–127.359] | 0.443; 0.442 [0.433–0.454] | 5.539; 5.558 [5.453–5.604] | 1202.226; 1194.616 [1190.050–1219.106] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | JS | 557.052; 555.764 [553.435–561.550] | 2.437; 2.442 [2.389–2.483] | 5.408; 5.450 [5.327–5.466] | 1630.584; 1628.490 [1620.978–1641.830] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Native | 172.193; 172.063 [171.657–172.796] | 1.541; 1.537 [1.514–1.570] | 5.543; 5.520 [5.490–5.610] | 1242.894; 1242.695 [1234.458–1251.267] |
| Three-plugin chain raw 0-edit (react-dashboard 24k) | Wasm | 913.770; 898.017 [896.621–945.845] | 97.323; 97.367 [96.979–97.593] | 5.570; 5.524 [5.501–5.665] | 1982.597; 1971.743 [1963.625–2012.568] |
| Empty plugin (react-dashboard 24k) | No plugin | 127.162; 127.185 [126.504–127.854] | 0.439; 0.427 [0.420–0.463] | 5.608; 5.548 [5.490–5.780] | 1193.884; 1194.843 [1174.061–1211.915] |
| Empty plugin (react-dashboard 24k) | JS | 454.934; 450.192 [448.741–464.545] | 2.073; 2.064 [2.051–2.101] | 5.486; 5.520 [5.412–5.538] | 1524.727; 1526.919 [1514.351–1534.008] |
| Empty plugin (react-dashboard 24k) | Native | 140.360; 139.667 [139.200–141.872] | 1.382; 0.838 [0.818–2.490] | 5.491; 5.473 [5.437–5.564] | 1210.691; 1209.255 [1206.979–1215.710] |
| Empty plugin (react-dashboard 24k) | Wasm | 371.203; 367.939 [362.506–382.866] | 14.537; 14.038 [13.942–15.635] | 5.480; 5.489 [5.441–5.509] | 1437.531; 1435.998 [1429.989–1445.392] |

See `plugin-bench/README.md` for timing scope and reproduction steps. `environment.json` records the machine, versions, and sampling settings. `validation-*.json` records edit checks and output hashes. `samples.jsonl` contains all raw samples.
