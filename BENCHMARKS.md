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

## v0.2.0 development measurement

One Windows run per scenario on the same processor identifier and OS above; times are milliseconds and include process startup. Hash-only and capture runs were sequential, so caching affects comparisons. No peak memory measurement was available. The detailed check changed one file; sizes below describe source bytes before that change. Baseline sizes are serialized bytes, not raw content. The binary and oversize cases exceeded the default 1 MiB limit and were not captured; the 500,000-byte text and 21,000-byte repetitive cases exceed the detailed line-computation bound.

| Fixture | Raw bytes | Hash start | Hash check | Capture start | Detailed check | Capture baseline bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 files | 1,100 | 187.3 | 55.2 | 60.8 | 86.2 | 23,093 |
| 1,000 files | 11,000 | 195.6 | 348.8 | 257.5 | 505.5 | 229,195 |
| 10,000 files | 110,000 | 1,752.0 | 3,400.6 | 2,655.9 | 4,929.0 | 2,308,197 |
| Large text | 500,000 | 170.4 | 20.3 | 412.2 | 856.3 | 600,623 |
| Binary | 2,097,152 | 23.0 | 16.1 | 21.6 | 18.4 | 651 |
| Repetitive text | 21,000 | 37.5 | 16.5 | 32.5 | 50.5 | 24,627 |
| Oversize text | 2,097,152 | 25.3 | 16.9 | 22.4 | 18.9 | 653 |

## v0.3.0 development measurement

One run on the Windows machine described above, using 100 small files and three sessions. Wall-clock times include process startup and caching; these are not statistically rigorous comparisons. Default hash-only start took 66.5 ms; named capture start 83.2 ms; a third hash-only session 64.8 ms; listing three sessions 31.6 ms; a named detailed check including history recording 81.4 ms; and retrieving one history record 28.6 ms (164 serialized bytes). A separate sequence of 501 checks took 19,606.5 ms; 500 retained records occupied 80,501 bytes and retrieval took 226 ms including PowerShell JSON parsing. Memory was not measured.

## v1.0.0 integration smoke test

On the same Windows system, a single run in a temporary two-file Git repository measured 140.5 ms to create a named capture baseline with Git context and 145.7 ms for a Git-aware detailed JSON check after two modifications. Times include PowerShell and process startup, and are not benchmarks or cross-platform claims. The check returned exit code 3 and left the Git index and HEAD unchanged.
