# cursor-metric

[日本語](README.ja.md)

Prints the size of the pointer that Windows sends to each display, as reported by DXGI desktop duplication. It is useful for checking how a pointer scales between displays. The desktop image itself is never read, and nothing is changed or saved.

```powershell
cargo run --release -- 30
```

The number is the time in seconds, from 1 to 180. The default is 8. Move the pointer between displays while it runs.

| Field | |
|---|---|
| `visible` | Size of everything that is not fully transparent, including the shadow |
| `alpha128` | Size of the parts that are at least half opaque |
| `shown_ms` | Time since the pointer appeared on that display |
| `previous_ms` | How long the previous shape lasted |
| `cached=true` | The last known shape was used again |

Sizes are in pixels. `shape=pending` and `no visible separate pointer sample` mean that DXGI did not provide a shape. Very short changes can be merged into one.

## License

MIT
