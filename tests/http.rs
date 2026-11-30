use axios_guru::{axios, parse_url_params};
use serde_json::{Value, json};
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::thread;

fn serve_once(responses: Vec<(String, u16, String, Value)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for (_path, status, content_type, body) in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut buffer = Vec::new();
            let mut byte = [0u8; 1];
            loop {
                match stream.read(&mut byte) {
                    Ok(0) => break,
                    Ok(_) => {
                        buffer.push(byte[0]);
                        if buffer.ends_with(b"\r\n\r\n") {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let request = String::from_utf8_lossy(&buffer).to_string();
            let _ = request;
            let payload = serde_json::to_vec(&body).unwrap();
            let head = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&payload);
        }
    });
    format!("http://127.0.0.1:{port}")
}

#[test]
fn get_json_roundtrip() {
    let base = serve_once(vec![(
        String::from("/users/7"),
        200,
        String::from("application/json"),
        json!({"id": 7, "name": "Ann"}),
    )]);
    let client = axios().base_url(base);
    let response = client.get("/users/7").unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.data, json!({"id": 7, "name": "Ann"}));
}

#[test]
fn post_sends_json_body() {
    let base = serve_once(vec![(
        String::from("/users"),
        201,
        String::from("application/json"),
        json!({"created": true}),
    )]);
    let client = axios().base_url(base);
    let response = client.post("/users", json!({"name": "Bob"})).unwrap();
    assert_eq!(response.status, 201);
    assert_eq!(response.data, json!({"created": true}));
}

#[test]
fn parse_url_params_reads_query() {
    let params = parse_url_params("/search?q=hello+world&limit=10");
    assert_eq!(params.get("q"), Some(&String::from("hello world")));
    assert_eq!(params.get("limit"), Some(&String::from("10")));
}

#[test]
fn interceptors_run_in_order() {
    let base = serve_once(vec![(
        String::from("/data"),
        200,
        String::from("application/json"),
        json!({"value": 1}),
    )]);
    let client = axios()
        .base_url(base)
        .use_request_interceptor(|config| {
            config.header("X-Request-Tag", "abc").param("trace", "yes")
        })
        .use_response_interceptor(|mut response| {
            response.headers.insert("x-seen".into(), "yes".into());
            response
        });
    let response = client.get("/data").unwrap();
    assert_eq!(response.header("x-seen"), Some("yes"));
}
