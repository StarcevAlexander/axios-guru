# axios-guru

**Axios-style HTTP client for Rust** — instance defaults, method helpers, query params serialization, JSON bodies, request/response interceptors, axios-shaped errors and a zero-dependency HTTP/1.1 transport on `std::net`.

## Install

```toml
[dependencies]
axios-guru = "0.1"
```

The only dependency is `serde_json`.

## Usage

```rust
use axios_guru::axios;

let client = axios().base_url("http://127.0.0.1:8080");
let response = client.get("/users/7")?;
assert_eq!(response.status, 200);
let user = &response.data["name"];
```

`get`/`post`/`put`/`delete`/`patch` cover the verb zoo; JSON bodies are serialized automatically on write methods.

## Config and merging

```rust
use axios_guru::Config;

let config = Config::get("/search")
    .param("q", "hello world")
    .param("limit", "10")
    .header("Authorization", "Bearer token")
    .timeout_ms(5000);
```

Instance defaults are merged with per-request configs: scalars from the request win, headers and params are joined.

## Interceptors

```rust
let client = axios()
    .use_request_interceptor(|config| config.header("X-Request-Tag", "abc"))
    .use_response_interceptor(|response| response);
```

Request interceptors run in insertion order before send; response interceptors run in insertion order after it.

## Error shape

```rust
use axios_guru::AxiosError;

match client.get("/missing") {
    Err(error) => {
        // error.status: Option<u16>, error.response_body: Option<String>
    }
    Ok(_) => {}
}
```

By default any status outside `200..300` becomes `AxiosError` with the status code and response body attached — same contract as axios `validateStatus`. Override it with `Config::validate_status_with`.

## Query params

`params` are percent-encoded into the query string (`encode`, `decode`, `parse_url_params` round-trip, spaces as `+`).

## Transport notes

The built-in transport speaks HTTP/1.1 over plain TCP (`std::net`): host/content-length/connection headers, `Content-Length` and `chunked` body reading, connect timeout support. `https://` URLs return a descriptive error — point the client at an `http://` origin or a local TLS-terminating proxy.

## What is verified

Integration tests run against a local mock `TcpListener` server: GET round-trip with a JSON payload, POST body serialization, query param parsing and interceptor ordering.
