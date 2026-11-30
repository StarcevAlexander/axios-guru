use crate::config::{Config, build_full_url};
use crate::{AxiosError, Response};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead as _, Read as _, Write as _};
use std::net::TcpStream;
use std::sync::Arc;

pub type RequestInterceptor = Arc<dyn Fn(Config) -> Config + Send + Sync>;
pub type ResponseInterceptor = Arc<dyn Fn(Response) -> Response + Send + Sync>;

#[derive(Debug, Clone, Default)]
pub struct AxiosDefaults {
    pub base_url: String,
    pub headers: BTreeMap<String, String>,
    pub timeout_ms: Option<u64>,
}

pub fn defaults(base_url: impl Into<String>) -> AxiosDefaults {
    AxiosDefaults {
        base_url: base_url.into(),
        headers: BTreeMap::new(),
        timeout_ms: None,
    }
}

pub struct AxiosInstance {
    defaults: Config,
    request_interceptors: Vec<RequestInterceptor>,
    response_interceptors: Vec<ResponseInterceptor>,
}

impl Default for AxiosInstance {
    fn default() -> Self {
        Self::new()
    }
}

impl AxiosInstance {
    pub fn new() -> Self {
        Self {
            defaults: Config::default(),
            request_interceptors: Vec::new(),
            response_interceptors: Vec::new(),
        }
    }

    pub fn with_defaults(defaults: AxiosDefaults) -> Self {
        let config = Config {
            base_url: defaults.base_url.clone(),
            headers: defaults.headers.clone(),
            timeout_ms: defaults.timeout_ms,
            ..Config::default()
        };
        Self {
            defaults: config,
            request_interceptors: Vec::new(),
            response_interceptors: Vec::new(),
        }
    }

    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.defaults.base_url = base_url.into();
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.defaults.headers.insert(name.into(), value.into());
        self
    }

    pub fn timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.defaults.timeout_ms = Some(timeout_ms);
        self
    }

    pub fn use_request_interceptor<F>(mut self, interceptor: F) -> Self
    where
        F: Fn(Config) -> Config + Send + Sync + 'static,
    {
        self.request_interceptors.push(Arc::new(interceptor));
        self
    }

    pub fn use_response_interceptor<F>(mut self, interceptor: F) -> Self
    where
        F: Fn(Response) -> Response + Send + Sync + 'static,
    {
        self.response_interceptors.push(Arc::new(interceptor));
        self
    }

    pub fn request(&self, config: &Config) -> Result<Response, AxiosError> {
        let mut merged = crate::config::merge_configs(&self.defaults, config);
        for interceptor in &self.request_interceptors {
            merged = interceptor(merged);
        }
        if merged.headers.is_empty() {
            merged.headers = self.defaults.headers.clone();
        }
        let mut response = send(&merged)?;
        for interceptor in &self.response_interceptors {
            response = interceptor(response);
        }
        Ok(response)
    }

    pub fn get(&self, url: impl Into<String>) -> Result<Response, AxiosError> {
        self.request(&Config::get(url))
    }

    pub fn post(&self, url: impl Into<String>, body: Value) -> Result<Response, AxiosError> {
        self.request(&Config::post(url).body(body))
    }

    pub fn put(&self, url: impl Into<String>, body: Value) -> Result<Response, AxiosError> {
        self.request(&Config::put(url).body(body))
    }

    pub fn delete(&self, url: impl Into<String>) -> Result<Response, AxiosError> {
        self.request(&Config::delete(url))
    }

    pub fn patch(&self, url: impl Into<String>, body: Value) -> Result<Response, AxiosError> {
        self.request(&Config::patch(url).body(body))
    }
}

pub fn send(config: &Config) -> Result<Response, AxiosError> {
    let url = build_full_url(config);
    let host = url
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string();
    if url.starts_with("https://") {
        return Err(AxiosError {
            message: String::from(
                "https is not supported by the zero-dependency transport; use http:// or an external TLS proxy",
            ),
            status: None,
            response_body: None,
        });
    }
    let stream = match config.timeout_ms {
        Some(milliseconds) => connect_with_timeout(&host, milliseconds)?,
        None => TcpStream::connect(&host).map_err(|error| AxiosError {
            message: format!("connection to {host} failed: {error}"),
            status: None,
            response_body: None,
        })?,
    };
    write_request(stream, config, &url)
}

fn connect_with_timeout(address: &str, milliseconds: u64) -> Result<TcpStream, AxiosError> {
    use std::net::ToSocketAddrs;
    let addresses: Vec<_> = address
        .to_socket_addrs()
        .map_err(|error| AxiosError {
            message: format!("failed to resolve {address}: {error}"),
            status: None,
            response_body: None,
        })?
        .collect();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(milliseconds);
    let mut last_error = None;
    for address in addresses {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match TcpStream::connect_timeout(&address, remaining) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = Some(error),
        }
    }
    Err(AxiosError {
        message: format!(
            "connection to {address} timed out after {milliseconds} ms: {}",
            last_error
                .map(|error| error.to_string())
                .unwrap_or_default()
        ),
        status: None,
        response_body: None,
    })
}

fn write_request(
    mut stream: TcpStream,
    config: &Config,
    url: &str,
) -> Result<Response, AxiosError> {
    let body = config
        .body
        .as_ref()
        .map(|value| serde_json::to_vec(value).unwrap_or_default())
        .unwrap_or_default();
    let mut head = format!("{} {url} HTTP/1.1\r\n", config.method);
    let mut headers = config.headers.clone();
    headers
        .entry(String::from("host"))
        .or_insert_with(|| default_host(url));
    if !body.is_empty() {
        headers
            .entry(String::from("content-type"))
            .or_insert_with(|| String::from("application/json"));
        headers
            .entry(String::from("content-length"))
            .or_insert_with(|| body.len().to_string());
    }
    headers
        .entry(String::from("connection"))
        .or_insert_with(|| String::from("close"));
    for (name, value) in &headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(&body))
        .map_err(|error| AxiosError {
            message: format!("failed to write request: {error}"),
            status: None,
            response_body: None,
        })?;

    let mut reader = std::io::BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|error| AxiosError {
            message: format!("failed to read status line: {error}"),
            status: None,
            response_body: None,
        })?;
    let mut parts = status_line.trim_end().splitn(3, ' ');
    let _version = parts.next().unwrap_or_default();
    let status: u16 = parts
        .next()
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| AxiosError {
            message: format!("malformed status line: {status_line:?}"),
            status: None,
            response_body: None,
        })?;
    let status_text = parts.next().unwrap_or_default().to_string();

    let mut headers = BTreeMap::new();
    let mut content_length = 0usize;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|error| AxiosError {
            message: format!("failed to read headers: {error}"),
            status: None,
            response_body: None,
        })?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_lowercase();
            let value = value.trim().to_string();
            if name == "content-length" {
                content_length = value.parse().unwrap_or(0);
            }
            if name == "transfer-encoding" && value.to_lowercase().contains("chunked") {
                chunked = true;
            }
            headers.insert(name, value);
        }
    }

    let data = if chunked {
        read_chunked(&mut reader)?
    } else {
        let mut data = vec![0u8; content_length];
        reader.read_exact(&mut data).map_err(|error| AxiosError {
            message: format!("failed to read body: {error}"),
            status: None,
            response_body: None,
        })?;
        data
    };

    let data = if headers
        .get("content-type")
        .map(|content_type| content_type.contains("json"))
        .unwrap_or(false)
        && !data.is_empty()
    {
        serde_json::from_slice(&data)
            .unwrap_or(Value::String(String::from_utf8_lossy(&data).to_string()))
    } else {
        Value::String(String::from_utf8_lossy(&data).to_string())
    };

    let response = Response {
        status,
        status_text,
        headers,
        data,
    };
    let validate = config
        .validate_status
        .unwrap_or(|status| (200..300).contains(&status));
    if validate(response.status) {
        Ok(response)
    } else {
        Err(AxiosError {
            message: format!("Request failed with status code {}", response.status),
            status: Some(response.status),
            response_body: Some(response.text()),
        })
    }
}

fn read_chunked(reader: &mut std::io::BufReader<TcpStream>) -> Result<Vec<u8>, AxiosError> {
    let mut data = Vec::new();
    loop {
        let mut size_line = String::new();
        reader
            .read_line(&mut size_line)
            .map_err(|error| AxiosError {
                message: format!("failed to read chunk size: {error}"),
                status: None,
                response_body: None,
            })?;
        let size = usize::from_str_radix(size_line.trim(), 16).map_err(|error| AxiosError {
            message: format!("bad chunk size {size_line:?}: {error}"),
            status: None,
            response_body: None,
        })?;
        if size == 0 {
            let mut trailing = String::new();
            let _ = reader.read_line(&mut trailing);
            break;
        }
        let mut chunk = vec![0u8; size];
        reader.read_exact(&mut chunk).map_err(|error| AxiosError {
            message: format!("failed to read chunk: {error}"),
            status: None,
            response_body: None,
        })?;
        data.extend_from_slice(&chunk);
        let mut crlf = [0u8; 2];
        let _ = reader.read_exact(&mut crlf);
    }
    Ok(data)
}

fn default_host(url: &str) -> String {
    url.trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string()
}
