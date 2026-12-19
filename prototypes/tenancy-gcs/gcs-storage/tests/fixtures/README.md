# Test fixtures — none of these are credentials

| File | What it is |
| --- | --- |
| `TEST-ONLY-service-account-key.pem` | A throwaway RSA-2048 key generated with `openssl genpkey` for this prototype's tests. It protects nothing and is not registered with any account. |
| `conformance/` | Google's published V4 signed URL conformance suite and its dummy service-account key, copied verbatim from [`googleapis/google-cloud-rust`](https://github.com/googleapis/google-cloud-rust) (`google-cloud-storage/src/storage/conformance/`, Apache-2.0). `v4_signatures.json` holds 29 vectors; `TEST-ONLY-service-account.json` is the matching `not-a-test` key. |

Nothing here may be reused outside these tests. Real deployments read a service-account key or an
access token from the environment; this crate never loads one itself.
