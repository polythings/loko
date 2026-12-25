# loko-object-store

A [loko](https://github.com/polythings/loko) `Store` over an [`object_store`](https://crates.io/crates/object_store)
client: S3, GCS, Azure, local files, memory, and anything else that implements `ObjectStore`.

```rust
use std::sync::Arc;

use loko_object_store::ObjectStoreAdapter;
use object_store::memory::InMemory;

let store = ObjectStoreAdapter::new(Arc::new(InMemory::new()), "memory://");
// Or from a URL, with feature `aws` of this crate and of `object_store`:
// let store = ObjectStoreAdapter::from_url("s3://bucket/warehouse", [("aws_region", "us-east-2")])?;
```

- loko names objects by absolute URI; the adapter maps them to paths under its root (`s3://bucket/`, or
  `file:///` for local files).
- Put-if-absent, the commit primitive, is `PutMode::Create`; another writer's object reads as `false`.
- `object_store`'s clients repeat requests after a server error. A put-if-absent that was carried out the first time
  would then be refused, and read as `false`, too. A repeated delete could take what another writer has put there since.
  So the adapter sends both with a second client, which repeats nothing:
  - `from_url` builds it with this crate's feature for the backend: `aws`, `gcp`, `azure`, or `http`. Without the
    feature, a put-if-absent in S3, GCS, or Azure is an error, and a delete may be repeated.
  - `new` has only the client that you pass. For a store behind a network, add a second one with `with_once`, built with
    `RetryConfig { max_retries: 0, .. }`.
- Listing is by string prefix (`…/metadata/v`), done by listing the prefix's directory.
- The crate enables no `object_store` backends: turn on the ones you need (`aws`, `gcp`, `azure`, `http`, `fs`, or the
  `*-base` variants for WebAssembly) on your own `object_store` dependency. This crate's features turn on the `*-base`
  variants, which have no HTTP client of their own.

Apache License 2.0.
