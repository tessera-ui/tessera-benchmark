# Timed desktop UI experiment

| Framework | Scenario | Callback FPS | p95 interval (ms) | Avg working set (MiB) | Avg private commit (MiB) |
|---|---|---:|---:|---:|---:|
| compose | idle | n/a | n/a | 197.8 | 566.3 |
| compose | scroll | 133.50 | 13.289 | 291.7 | 655.4 |
| egui | idle | n/a | n/a | 217.0 | 443.5 |
| egui | scroll | 156.13 | 8.919 | 222.0 | 447.2 |
| gpui | idle | n/a | n/a | 58.8 | 87.4 |
| gpui | scroll | 160.62 | 6.802 | 14.7 | 93.1 |
| gpui-fast | idle | n/a | n/a | 60.8 | 89.1 |
| gpui-fast | scroll | 160.02 | 6.886 | 65.9 | 96.7 |
| nsh | idle | n/a | n/a | 55.5 | 54.9 |
| nsh | scroll | 159.36 | 8.239 | 66.8 | 64.8 |
| tessera | idle | n/a | n/a | 129.3 | 194.9 |
| tessera | scroll | 164.79 | 6.745 | 144.2 | 203.8 |
