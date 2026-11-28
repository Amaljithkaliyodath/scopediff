# Local measurements

Measured on Windows NT 10.0.26300, AMD64 Family 23 Model 104 Stepping 1 (processor identifier; detailed hardware information was unavailable). The optimized Windows executable ran once per isolated project on the local filesystem. Times include process startup and are wall-clock milliseconds; they are not a statistically rigorous benchmark. Memory was not measured. The 100 MiB file was created with `SetLength` and may be sparse; storage caching and filesystem behavior affect the result.

| Scenario | Data | Start (ms) | Check (ms) |
| --- | ---: | ---: | ---: |
| 100 files | 1,000 bytes | 63.9 | 72.6 |
| 1,000 files | 10,000 bytes | 255.3 | 400.6 |
| 10,000 files | 100,000 bytes | 1,891.3 | 3,550.1 |
| One binary file | 104,857,600 bytes | 132.3 | 130.8 |
| 30 nested directories, 1 leaf, 1,000 excluded target files | 4 bytes scanned | 62.2 | 43.4 |

Measurements are observations from one machine, not performance guarantees or cross-platform comparisons.
