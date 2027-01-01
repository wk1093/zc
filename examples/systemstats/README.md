# System Stats Example

A small Linux terminal dashboard for aggregate CPU usage, RAM, swap, and load
averages. It reads `/proc/stat`, `/proc/meminfo`, and `/proc/loadavg` using zstd
and draws the dashboard with the registry's `ansi` package.

From the repository root:

```sh
zc run examples/systemstats
zc run examples/systemstats -- --once
```

The dashboard refreshes about once a second. Its CPU and RAM charts fill and
resize with the terminal (minimum 36 columns by 15 rows). On a UTF-8 terminal,
partial blocks show changes smaller than one text row. Both charts use a fixed
0–100% scale and show one sample per column, newest on the right. The dashboard
keeps the latest 512 samples. CPU usage is the change in busy time between
readings. RAM used is `MemTotal - MemAvailable`. Load averages are shown for
1, 5, and 15 minutes.

Press Ctrl+C to quit. `--once`, redirected output, and `TERM=dumb` print one
plain-text snapshot with compact sparklines after the initial CPU measurement. Set
`NO_COLOR=1` to disable color without stopping live refresh.
