use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct AxiosError {
    pub message: String,
    pub status: Option<u16>,
    pub response_body: Option<String>,
}

impl std::fmt::Display for AxiosError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(status) = self.status {
            write!(f, " (status {status})")?;
        }
        Ok(())
    }
}

impl std::error::Error for AxiosError {}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response {
    pub status: u16,
    pub status_text: String,
    pub headers: BTreeMap<String, String>,
    pub data: Value,
}

impl Response {
    pub fn text(&self) -> String {
        match &self.data {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(&name.to_lowercase()).map(String::as_str)
    }
}

type Value = serde_json::Value;

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub base_url: String,
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub params: BTreeMap<String, String>,
    pub body: Option<Value>,
    pub timeout_ms: Option<u64>,
    pub validate_status: Option<fn(u16) -> bool>,
}

impl Config {
    pub fn with_method(method: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            method: method.into().to_uppercase(),
            url: url.into(),
            ..Self::default()
        }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Self::with_method("GET", url)
    }

    pub fn post(url: impl Into<String>) -> Self {
        Self::with_method("POST", url)
    }

    pub fn put(url: impl Into<String>) -> Self {
        Self::with_method("PUT", url)
    }

    pub fn delete(url: impl Into<String>) -> Self {
        Self::with_method("DELETE", url)
    }

    pub fn patch(url: impl Into<String>) -> Self {
        Self::with_method("PATCH", url)
    }

    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }

    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.insert(name.into(), value.into());
        self
    }

    pub fn body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }

    pub fn timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = Some(timeout_ms);
        self
    }

    pub fn validate_status_with(mut self, check: fn(u16) -> bool) -> Self {
        self.validate_status = Some(check);
        self
    }
}

pub fn merge_configs(base: &Config, override_config: &Config) -> Config {
    let mut merged = base.clone();
    if !override_config.base_url.is_empty() {
        merged.base_url = override_config.base_url.clone();
    }
    if !override_config.url.is_empty() {
        merged.url = override_config.url.clone();
    }
    if !override_config.method.is_empty() {
        merged.method = override_config.method.clone();
    }
    if let Some(timeout) = override_config.timeout_ms {
        merged.timeout_ms = Some(timeout);
    }
    if let Some(check) = override_config.validate_status {
        merged.validate_status = Some(check);
    }
    for (name, value) in &override_config.headers {
        merged.headers.insert(name.clone(), value.clone());
    }
    for (name, value) in &override_config.params {
        merged.params.insert(name.clone(), value.clone());
    }
    if override_config.body.is_some() {
        merged.body = override_config.body.clone();
    }
    merged
}

pub fn build_full_url(config: &Config) -> String {
    let base = config.base_url.trim_end_matches('/');
    let path = if config.url.starts_with('/') {
        config.url.clone()
    } else {
        format!("/{}", config.url)
    };
    let mut url = format!("{base}{path}");
    if !config.params.is_empty() {
        let pairs: Vec<String> = config
            .params
            .iter()
            .map(|(name, value)| {
                format!("{}={}", crate::url::encode(name), crate::url::encode(value))
            })
            .collect();
        url.push('?');
        url.push_str(&pairs.join("&"));
    }
    url
}

impl PartialEq for Config {
    fn eq(&self, other: &Self) -> bool {
        self.base_url == other.base_url
            && self.url == other.url
            && self.method == other.method
            && self.headers == other.headers
            && self.params == other.params
            && self.body == other.body
            && self.timeout_ms == other.timeout_ms
    }
}
