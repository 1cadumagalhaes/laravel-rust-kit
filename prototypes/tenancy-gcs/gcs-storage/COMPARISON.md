# GCS storage for `laravel-rust 0.4.0` — three-way comparison

Measured 2026-12-19 on this worktree, branch `phase0/tenancy-gcs`.
Everything below is either read out of the pinned crate sources or produced by a command shown
alongside the number. Claims that come from vendor documentation instead of a local measurement say
so.

---

## 1. What `laravel-rust 0.4.0` actually offers

### 1.1 There is no extension point

| Question | Answer | Evidence |
| --- | --- | --- |
| Is there a `StorageManager::extend`? | **No.** | `laravel-rust-http-0.4.0/src/storage.rs:42-232` — the public methods are `new`, `disk`, `default_disk`, `build`, `fake`. |
| Is there any public trait a custom driver can implement? | **No.** The only public trait in the module is `Contents`, which describes what `put` accepts. | `grep -rn "pub trait" src/storage/` → `disk.rs:1065` only. |
| Is `Disk` closed? | **Yes.** | `pub struct Disk(pub(crate) Arc<Backend>)` (`disk.rs:70`); `pub(crate) enum Backend { Store, ReadThrough }` and `pub(crate) enum Store { Local, #[cfg(feature="s3")] S3, LaravelCloud }` (`disk.rs:72-84`). The field and both enums are crate-private, so nothing outside `laravel_http` can build a `Disk`. |
| Can a new backend be configured? | **No.** | `laravel_core::config::filesystems::DiskConfig` is a closed enum `Local \| S3 \| LaravelCloud \| ReadThrough` (`filesystems.rs:103-114`), and `StorageManager::open` matches it exhaustively (`storage.rs:138-176`). |
| Can a driver produce `laravel::storage::InvalidPath`? | **No.** | `pub struct InvalidPath { path: String, reason: String }` has private fields and only `path()`/`reason()` accessors (`laravel-rust-http-0.4.0/src/storage/error.rs:46-63`); the only constructor is `pub(crate) fn invalid_path` (`error.rs:110`). |

Consequence: a GCS driver cannot be a named disk. It is a container service that application code
calls directly, and its errors align with Laravel's by *wording and status*, not by type.
`GcsError` does that: its `Display` is byte-identical to `InvalidPath`'s sentence, and it derives
`laravel::errors::Status` so the framework's blanket `impl<E: Into<anyhow::Error>> From<E> for
laravel::Error` maps `NotFound` to `404` and everything else to `500`.

### 1.2 What the `s3` feature can and cannot do against GCS's XML Interop API

`laravel-rust/Cargo.toml:147-152` enables `aws-sdk-s3 1` (`sigv4a`, `http-1x`, `rt-tokio`) and
`aws-smithy-http-client 1.5` (`rustls-aws-lc-rs`).

| Capability against GCS | Status | Evidence |
| --- | --- | --- |
| Object CRUD (list/read/write/copy/delete, multipart) over `https://storage.googleapis.com` | **Works.** `S3Disk::endpoint(..)` + `.path_style()` map to `AWS_ENDPOINT` / `AWS_USE_PATH_STYLE_ENDPOINT`. | `filesystems.rs:210-215, 278-290`; `s3.rs:44-70` (`bucket_url`). |
| Credentials: HMAC interoperability keys (`GOOG1…`/access id + secret) | **Works.** Only this mode exists. | `S3Credentials { access_key, secret_key, session_token }` read from `AWS_ACCESS_KEY_ID`/`AWS_SECRET_ACCESS_KEY`/`AWS_SESSION_TOKEN` (`filesystems.rs:175-185, 236-255`) or `S3Disk::credentials(..)`. |
| Service-account JSON key, ADC, Workload Identity Federation, impersonation, keyless `signBlob` | **None of these exist.** The SDK's default credential chain is AWS-only (instance role/SSO/profile). | `filesystems.rs:170-185` — no field or env var for them. |
| V4 **signed URLs** usable by GCS | **No.** `presign` builds `AWS4-HMAC-SHA256` presigned URLs. | `s3.rs:143-183` (`aws_sdk_s3::presigning::PresigningConfig`). GCS's signed-URL algorithms are `GOOG4-RSA-SHA256` (service account) and `GOOG4-HMAC-SHA256` (HMAC key) — `AWS4-*` is not among them (Google's V4 signing documentation; not tested against a live bucket here). So `Disk::temporary_url` / `temporary_upload_url` cannot serve GCS. |
| `Content-Type`-bound upload URL | The knob exists (`temporary_upload_url_with_type`, `web.rs:311-330`) but inherits the wrong algorithm. |  |
| Uniform Bucket-Level Access (UBLA) | **Not an obstacle**: the driver sends no ACLs at all. | `filesystems.rs:198` — "The disk's requests send no ACL"; `s3.rs` never sets `acl`. |
| Region | Required and must be non-empty; GCS ignores the value, so any placeholder works. | `storage.rs:150-153`. |
| Largest streamed upload | ~78 GiB (8 MiB parts × 10 000). | `storage.rs:37-38`. |

**Verdict on the S3 route:** usable for object CRUD against GCS with long-lived HMAC keys, and
unusable for GCS signed URLs. It also leaves the keyless-authentication story — the reason a GKE or
Cloud Run deployment usually wants GCS — entirely unaddressed.

---

## 2. The three options, measured

Numbers come from `comparison-probe/` (three standalone crates with only the option's own
dependencies; run `comparison-probe/bench.sh` to reproduce). Dependency counts are
`cargo tree -e normal --prefix none | sed 's/ v.*//' | sort -u | wc -l`; build times are a cold
`cargo build --release` in an empty `CARGO_TARGET_DIR` on this machine. The probe's option C is
minimal (`comparison-probe/opt-c/Cargo.toml`); the full `gcs-storage/Cargo.toml` adds `base64`,
`async-trait`, `bytes`, `futures-util`, and the `reqwest` `stream` feature (plus the shared
`laravel-rust` dependency), so the counts above stay option-specific rather than app-wide.

| | **A. `object_store`** | **B. `google-cloud-storage`** | **C. direct REST + own V4 signer** |
| --- | --- | --- | --- |
| Version checked (crates.io, 2026-12-19) | `object_store 0.14.3` (published 2026-12-13, Apache Arrow) | `google-cloud-storage 1.23.0` (published 2026-12-15, **official Google Cloud Rust SDK**, `googleapis/google-cloud-rust`; the crate name was donated by the `gcloud-storage` author) | this crate: `reqwest` + `rsa` + `sha2` + `chrono` + `serde` |
| Older community crate | — | `gcloud-storage 1.3.1` (2026-11-24) is the previous, still-maintained community client; it is now the "legacy" name | — |
| Normal dependency count | **122** | **177** | **120** |
| Cold `--release` build | **56.9 s** | **186.2 s** | **39.1 s** |
| Native crypto in the tree | `aws-lc-sys` (for URL signing) | `aws-lc-sys` | `ring` in the probe; `aws-lc-sys` once `laravel-rust` is in the build, so **not a differentiator in this app** |
| Auth: service-account JSON key | `with_service_account_path` / `with_service_account_key` (`gcp/builder.rs:458-475`) | `google-cloud-auth` signer from a service-account JSON | `ServiceAccountRsaSigner` (this crate) |
| Auth: ADC / Workload Identity | `with_application_credentials` (`builder.rs:476`) | yes, via `google-cloud-auth` | **not implemented** — `AccessTokenSource` is a seam the app fills |
| Auth: keyless IAM `signBlob` | **yes** — `GcpSigningCredential { private_key: None }` calls `iam.serviceAccounts.signBlob` (`gcp/credential.rs:91-105`) | **yes** — `Signer` from `google-cloud-auth` | **yes** — `IamSignBlobSigner` with a pluggable transport |
| V4 signed URL support | `impl Signer for GoogleCloudStorage` (`gcp/mod.rs:362`), incl. `signed_url_opts` with `extra_query` + `signed_headers` | `SignedUrlBuilder` (`storage/signed_url.rs`), *verified in-crate against Google's `v4_signatures.json`* | `v4::prepare` + `UrlSigner`, verified against the same 29-vector suite here |
| Expiration bounds | rejects `> 604800` (`gcp/mod.rs:381`); **`0` is accepted** | no local bound check found (doc comment only) | rejects `0` and `604801`; accepts `1..=604800` |
| `Content-Type` bound into the signature | yes, via `signed_headers` | yes, via `with_header` | yes, `SignedUrlRequest::put` |
| URL styles | path-style and virtual-hosted via `with_url`/`with_base_url` | `UrlStyle::{PathStyle, BucketBoundHostname, VirtualHostedStyle}` | path, virtual-hosted, custom endpoint |
| Custom endpoint for `fake-gcs-server` | `with_url("http://host:port")` | `with_endpoint(..)` (`signed_url.rs:496`) | `UrlStyle::CustomEndpoint`, `GcsConfig::endpoint` |
| Streaming | yes (`GetResult` stream, multipart put) | yes (`unstable-stream` feature) | yes (`ByteStream` over `bytes_stream`) |
| Coupling | the whole SDK: signer, transport, credential chain, retry are one object | the whole SDK plus `google-cloud-auth`; the signer is a `google_cloud_auth::signer::Signer`, so signing is unusable without that auth stack | signing and transport are separate traits; either can be swapped or mocked |

Both A and B are meaningfully stronger on *batteries* than the sketch in ARCHITECTURE.md assumed: as
of 2026-12, keyless `signBlob` signing exists in both, and B ships Google's own conformance suite.

---

## 3. Decision

**Option C is implemented here**, and the honest reason is narrower than "the others are worse":
A and B are *not* strictly superior, and each is strictly worse on at least one axis this project
cares about.

1. **Nothing in A or B can be adopted without also adopting their transport and credential chain.**
   The driver here must post to the JSON API (`uploadType=media`, `alt=media`, `prefix=`), so the
   signing half has to be callable on its own. Both alternatives hand back a signed URL from inside
   their own client object.
2. **Size and build cost are measured, not imagined**: C is the smallest tree (120 vs 122 vs 177
   normal deps) and the fastest cold release build (39.1 s vs 56.9 s vs 186.2 s). B is ~4.8× C's
   build time.
3. **The expiry lower bound is a real gap**: `object_store` accepts `0` and B validates nothing
   locally; both then fail at GCS with a less obvious message. Tenants get URLs from
   user-triggered code, so the bound belongs in the driver.
4. **Correctness is not taken on faith.** The signer is checked against 20 of Google's own 29
   conformance vectors, byte for byte (URL, canonical request, string-to-sign, signature) — see
   §4. Two real bugs in this crate came out of that suite and would have shipped otherwise: the
   `x-goog-content-sha256` payload rule, and the fact that GCS signs the **bare host** while the URL
   keeps the port.
5. **What C gives up**: the SDK's retry/backoff, multipart, resumable uploads, credential refresh,
   and metadata caching. That is the genuine cost, and it is why the recommendation below is a
   hybrid rather than a victory lap.

**Recommended next step (Phase 1), not done here:** keep the `StorageDriver` trait as the
application-facing contract, and add a second backend, `ObjectStoreDriver`, wrapping
`object_store 0.14.3` behind it. That buys A's battle-tested transport, retry and keyless signing
while the trait keeps tenant scoping, error wording, and the framework boundary. Option B is the
fallback if a Google-maintained signed-URL implementation is a hard requirement; its cost is +57
normal dependencies and +147 s per cold build.

---

## 4. Verification performed

```
cargo test -- --nocapture           # 49 tests, exit 0
```

| Suite | Tests | What it proves |
| --- | --- | --- |
| unit (`path`, `v4`, `signer`, `driver`) | 20 | path rules, RFC 3986 encoding, canonical query ordering, header canonicalization, reserved-input rejection, expiry bounds, URL styles and config-level `url_style` precedence |
| `tenant_isolation` | 9 | traversal/absolute/backslash/NUL and percent-encoded (`%2e%2e`, `..%2f`) rejection/literal escaping, shared-store Tenant A vs Tenant B isolation, fail-closed scoped listing, status mapping |
| `v4_signed_urls` | 10 | byte-exact canonical request and string-to-sign for `GET` and `PUT`, RSA signature verified with `rsa::pkcs1v15::VerifyingKey`, `content-type;host` binding, expiry `0`/`604801`/`1`/`604800`, UTF-8 encoding, keyless `signBlob` producing the same signature as the local key |
| `v4_conformance` | 2 | **20 of Google's 29 published `v4_signatures.json` vectors match byte for byte**; 9 are out of scope (resumable `POST`, bucket-bound hostname, custom `hostname`, universe domain, emulator host) |
| `fake_gcs_integration` | 3 | against `fsouza/fake-gcs-server` on `127.0.0.1:14443`: text and 256-byte binary roundtrips, `exists`, `metadata`/`size`, prefix listing, streaming read, delete then `NotFound`, cross-tenant isolation, signed URL inspection |
| `laravel_interop` | 2 | the provider registers in a real `laravel::Application` and `laravel::storage::disk("local")` keeps writing alongside it; Laravel's `InvalidPath` message matches ours byte for byte |
| doc-tests | 3 | the examples in `lib.rs`, `tenant.rs`, `provider.rs` compile |

`fake-gcs-server` does **not** verify RSA signatures on V4 signed URLs and does not enforce the
OAuth token, so the integration suite proves the data path and the URL shape; signature soundness is
proven cryptographically in `v4_signed_urls` and against Google's vectors in `v4_conformance`.

The three integration tests **fail** rather than silently pass when no emulator answers on
`127.0.0.1:14443`: a green suite must never mean "nothing ran". `P0D_ALLOW_SKIP_GCS=1` opts out
explicitly on a machine without Docker.

---

## 5. Facts a Phase 1 plan can rely on

* A GCS driver is a **container service, not a disk**. Plan for `Inject<GcsDriver>` in handlers and
  a per-request `TenantScopedDisk` built from the authenticated account id — never from a request
  parameter.
* `laravel::storage::disk(..)` only works inside `Application::scope`, a request, a command, or
  `laravel::task::spawn`; the framework's own `StorageManager` panics elsewhere, and that includes
  `#[tokio::test]` bodies.
* Third-party storage errors cannot be `laravel::storage::InvalidPath`. Derive
  `laravel::errors::Status` and match the message.
* With the `s3` feature, GCS works for CRUD with HMAC keys and fails for signed URLs. Do not plan a
  "reuse the S3 disk for GCS" migration.
* `Cargo.lock` is committed; `laravel-rust` is pinned at `=0.4.0`.
