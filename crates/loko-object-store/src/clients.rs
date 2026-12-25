//! The clients of a store. `object_store`'s own repeat a request after a server error, which a put-if-absent and a delete
//! must not be. So a store behind a network has two.

use std::sync::Arc;

use object_store::{ObjectStore, ObjectStoreScheme, Result};
use url::Url;

/// The client that sends what must not be sent twice.
#[derive(Clone, Debug)]
pub(crate) enum Once {
    /// This one.
    Client(Arc<dyn ObjectStore>),
    /// There is none, since this feature is off.
    Missing(&'static str),
}

/// The clients of one store.
pub(crate) struct Clients {
    /// The one for everything else. It may repeat requests.
    pub(crate) store: Arc<dyn ObjectStore>,
    pub(crate) once: Once,
}

impl Clients {
    /// Those for the scheme and bucket of `url`. An option that the backend doesn't know is left out, as
    /// `object_store::parse_url_opts` does.
    pub(crate) fn open(url: &Url, options: Vec<(String, String)>) -> Result<Self> {
        let (scheme, _) = ObjectStoreScheme::parse(url)?;
        let feature = match scheme {
            #[cfg(feature = "aws")]
            ObjectStoreScheme::AmazonS3 => return networked::s3(url, options),
            #[cfg(feature = "gcp")]
            ObjectStoreScheme::GoogleCloudStorage => return networked::gcs(url, options),
            #[cfg(feature = "azure")]
            ObjectStoreScheme::MicrosoftAzure => return networked::azure(url, options),
            #[cfg(feature = "http")]
            ObjectStoreScheme::Http => return networked::http(url, options),
            #[cfg(not(feature = "aws"))]
            ObjectStoreScheme::AmazonS3 => Some("aws"),
            #[cfg(not(feature = "gcp"))]
            ObjectStoreScheme::GoogleCloudStorage => Some("gcp"),
            #[cfg(not(feature = "azure"))]
            ObjectStoreScheme::MicrosoftAzure => Some("azure"),
            // Memory and local files answer at once. HTTP has no put-if-absent, with the feature or without.
            _ => None,
        };
        let (store, _) = object_store::parse_url_opts(url, options)?;
        let store: Arc<dyn ObjectStore> = Arc::from(store);
        Ok(Self { once: feature.map_or_else(|| Once::Client(store.clone()), Once::Missing), store })
    }
}

#[cfg(any(feature = "aws", feature = "gcp", feature = "azure", feature = "http"))]
mod networked {
    use std::str::FromStr;

    use object_store::RetryConfig;

    use super::{Arc, Clients, ObjectStore, Once, Result, Url};

    /// The settings of a client that sends each request once.
    fn no_retries() -> RetryConfig {
        RetryConfig { max_retries: 0, ..RetryConfig::default() }
    }

    fn both(store: impl ObjectStore, once: impl ObjectStore) -> Clients {
        Clients { store: Arc::new(store), once: Once::Client(Arc::new(once)) }
    }

    /// `builder` with those of `options` whose keys it has.
    fn configured<B, K: FromStr>(builder: B, options: Vec<(String, String)>, set: impl Fn(B, K, String) -> B) -> B {
        let known =
            options.into_iter().filter_map(|(key, value)| Some((key.to_ascii_lowercase().parse().ok()?, value)));
        known.fold(builder, |builder, (key, value)| set(builder, key, value))
    }

    // The second client has the first one's credentials, so that they are fetched and renewed once.

    #[cfg(feature = "aws")]
    pub(super) fn s3(url: &Url, options: Vec<(String, String)>) -> Result<Clients> {
        use object_store::aws::{AmazonS3Builder, AmazonS3ConfigKey};
        let builder = AmazonS3Builder::new().with_url(url.as_str());
        let builder = configured(builder, options, |b, key: AmazonS3ConfigKey, value| b.with_config(key, value));
        let store = builder.clone().build()?;
        let once = builder.with_credentials(store.credentials().clone()).with_retry(no_retries()).build()?;
        Ok(both(store, once))
    }

    #[cfg(feature = "gcp")]
    pub(super) fn gcs(url: &Url, options: Vec<(String, String)>) -> Result<Clients> {
        use object_store::gcp::{GoogleCloudStorageBuilder, GoogleConfigKey};
        let builder = GoogleCloudStorageBuilder::new().with_url(url.as_str());
        let builder = configured(builder, options, |b, key: GoogleConfigKey, value| b.with_config(key, value));
        let store = builder.clone().build()?;
        let once = builder.with_credentials(store.credentials().clone()).with_retry(no_retries()).build()?;
        Ok(both(store, once))
    }

    #[cfg(feature = "azure")]
    pub(super) fn azure(url: &Url, options: Vec<(String, String)>) -> Result<Clients> {
        use object_store::azure::{AzureConfigKey, MicrosoftAzureBuilder};
        let builder = MicrosoftAzureBuilder::new().with_url(url.as_str());
        let builder = configured(builder, options, |b, key: AzureConfigKey, value| b.with_config(key, value));
        let store = builder.clone().build()?;
        let once = builder.with_credentials(store.credentials().clone()).with_retry(no_retries()).build()?;
        Ok(both(store, once))
    }

    #[cfg(feature = "http")]
    pub(super) fn http(url: &Url, options: Vec<(String, String)>) -> Result<Clients> {
        use object_store::ClientConfigKey;
        use object_store::http::HttpBuilder;
        let builder = HttpBuilder::new().with_url(url.as_str());
        let builder = configured(builder, options, |b, key: ClientConfigKey, value| b.with_config(key, value));
        let once = builder.clone().with_retry(no_retries()).build()?;
        Ok(both(builder.build()?, once))
    }
}
