pub mod config;
pub mod transport;
pub mod url;

pub use config::{AxiosError, Config, Response, build_full_url, merge_configs};
pub use transport::{AxiosDefaults, AxiosInstance, RequestInterceptor, ResponseInterceptor};

pub use transport::send as send_request;
pub use url::{decode, encode};

pub type Value = serde_json::Value;

pub fn axios() -> AxiosInstance {
    AxiosInstance::new()
}

pub fn parse_url_params(url: &str) -> std::collections::BTreeMap<String, String> {
    url::split_query_pairs(url)
}
