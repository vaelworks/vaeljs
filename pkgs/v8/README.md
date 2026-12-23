# `vaeljs.v8`

Blood bindings to V8 via Deno's [`rusty_v8`](https://github.com/denoland/rusty_v8) (`v158.1.0`) C ABI.

## Native Libraries (`pkgs/v8/lib/`)

The prebuilt static archives are ignored by git (`pkgs/v8/lib/`). Populate `librusty_v8.a` and `libtemporal_capi.a` (required by V8 158's Temporal builtins) before running `blood test pkgs/v8`:

```sh
mkdir -p pkgs/v8/lib
# 1. Fetch prebuilt librusty_v8.a (Linux x86_64):
curl -fsSL https://github.com/denoland/rusty_v8/releases/download/v158.1.0/librusty_v8_release_x86_64-unknown-linux-gnu.a.gz \
  | gunzip > pkgs/v8/lib/librusty_v8.a

# 2. Build temporal_capi 0.2.3 (zoneinfo64) as a staticlib into pkgs/v8/lib/libtemporal_capi.a.
```

## Running Tests

```sh
blood test pkgs/v8
```
