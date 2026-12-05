# Post-quantum TLS for outbound HTTPS

Date: 5 Dec 2026 (Europe/Stockholm). Scope: the `reqwest` client in `src-tauri`.

## Change

`reqwest` 0.12 now runs with `default-features = false` and `rustls-tls-native-roots-no-provider`. `rustls` 0.23 is a direct dependency on `aws-lc-rs` with `prefer-post-quantum`, so `X25519MLKEM768` leads `kx_groups`. `src/tls.rs` installs the provider once and every client is built through `tls::client_builder()`. Roots come from the OS store, as before.

## Dependency tree

| Crate | Before | After |
|---|---|---|
| openssl, openssl-sys, native-tls, hyper-tls | openssl 0.10.80 via reqwest default-tls | absent from lock and tree |
| ring | 0.17.14 via rustls and rustls-webpki | not in the compiled tree; one inert Cargo.lock line (below) |
| aws-lc-rs / aws-lc-sys | absent | 1.19.0 / 0.47.0 |
| rustls | 0.23.40 on ring | 0.23.40 on aws-lc-rs |

## Remaining paths

- `ring` 0.17.14 stays in `Cargo.lock` only as the optional dependency of `rustls-webpki` 0.103.13. The `ring` feature is off, so `cargo tree -e all --target all -i ring` prints nothing and the crate is not compiled. A lockfile search will still list it.
- `openssl-probe` 0.2.1 (via `rustls-native-certs`) only locates the system certificate bundle. It links no OpenSSL.
- The webview's own network stack (WebKitGTK) is outside this crate graph.
- `libssl-dev` is still installed in the CI and release workflows. Nothing in the tree needs it now; dropping it is a follow-up, not part of this change.
- Arch builders need a C compiler (`base-devel`) because `aws-lc-sys` builds AWS-LC from source. cmake was not on PATH for the local build of 0.47.0, which completed with gcc.

## Checks

PR CI runs the Rust build and tests only when a version field changes, so it may skip them on this change. Local results on this branch, 5 Dec 2026 (Europe/Stockholm):

- `cargo build` passed.
- `cargo clippy --all-targets` reported no new warnings.
- `cargo test`: 271 lib tests passed (2 ignored) and 24 cucumber scenarios passed.
- `tls::tests::provider_lists_x25519_mlkem768_first` asserts `kx_groups[0]` is `X25519MLKEM768`.
- `tls::tests::reqwest_client_hello_offers_x25519_mlkem768_first` sends a request through `client_builder()` to a local socket, parses the ClientHello, and asserts the first supported group is `0x11EC` with `X25519` also offered.
- Live check with the same feature set: `https://cloudflare.com/cdn-cgi/trace` returned `tls=TLSv1.3` and `kex=X25519MLKEM768`.

## Not covered

Servers without hybrid support fall back to `X25519`. Item 1 (owner-approval signing) is untouched.
