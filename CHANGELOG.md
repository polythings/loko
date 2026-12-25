# Changelog

All notable changes to loko. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Changed

- `Store::put_if_absent` and `Store::delete` say that a store must not repeat a request that failed or timed out. The
  store may have carried it out, and a repeated put-if-absent then says that an object was there already.
- **`loko-object-store`: a put-if-absent in S3, GCS, or Azure needs a feature.** `ObjectStoreAdapter::from_url` builds
  a second client, which repeats no requests, with the new features `aws`, `gcp`, `azure`, and `http`. Without the
  feature, `put_if_absent` is `Error::Unsupported` there, and says so. It worked before, but after a server error its
  `false` could mean the caller's own object. Everything else works without the features. `loko` passes them on as
  `object-store-aws`, `object-store-gcp`, `object-store-azure`, and `object-store-http`.

### Added

- `ObjectStoreAdapter::with_once`: the client that sends put-if-absent and deletes, for an adapter made from a client of
  your own.

### Fixed

- `loko-object-store` sent a put-if-absent or a delete again after a server error, as `object_store`'s clients do. If
  the store had carried it out, the put read as `false`, and the delete could take what another writer had put there
  since ([#17](https://github.com/polythings/loko/issues/17)).

## 0.2.0 (2026-10-22)

The first release of loko as a services library. It is version 0.2.0 because the `loko` name on crates.io carries an
unrelated 0.1.0 from 2022 (task scripting), by the same owner.

### Added

- `loko-clock`: the `Clock` service (`now`, `now_ms`, `sleep`), `TestClock`, `StdClock`, `TokioClock` (feature
  `tokio`), `JsClock` (feature `js`), and `OffsetClock`, a clock ahead or behind another.
- `loko-random`: the `Random` service, a source of `rand_core` generators (`rng()`, drawn from with no locks);
  `SeededRandom` (`SeededRng`, SplitMix64, for tests), `OsRandom` (feature `getrandom`, `OsRng`), `JsRandom` (feature
  `js`, `JsRng`), and `Random` for a `Mutex` around any seedable `rand_core` generator. The OS and JavaScript generators
  are `CryptoRng`, so code that makes secrets can ask for `Random<Rng: CryptoRng>`.
- `loko-env`: the `Env` service (`var`, `vars`), `SystemEnv`, and `MapEnv`.
- `loko-console`: the `Console` service (`print_line`, `print_error_line`), `StdConsole`, `TestConsole`, and
  `JsConsole` (feature `js`).
- `loko-store`: the `Store` service (objects by URI, with put-if-absent, multipart uploads, and prefix listing),
  `MemoryStore`, an error type, and the wrappers `CountingStore` (counts calls), `ReadOnlyStore` (refuses writes), and
  `PrefixedStore` (passes on only URIs under a prefix).
- `loko-object-store`: a `Store` over an `object_store` client, from a client or a URL.
- The service crates depend on nothing but `rand_core` (for `loko-random`); the macros are needed only to define
  new services.
- `loko-macros`: `#[service]`, which adds a `HasX` trait to a service trait `X` and makes every `HasX` an `X`, and
  `#[loko::bundle]`, which makes a struct each service its fields provide, and `#[wraps]`, which makes a wrapper
  that replaces some of a service's methods and forwards the rest.
- `loko`: the services under one crate (`loko::clock`, …, `loko::store` with feature `store`), the platforms
  `TestPlatform`, `StdPlatform`, `TokioPlatform`, and `JsPlatform`, and a prelude.
