use tauri::{AppHandle, Emitter, Manager};
use tiny_http::{Header, Response, Server};

pub fn start_ipc_server(app_handle: AppHandle) {
    std::thread::spawn(move || {
        let server = match Server::http("127.0.0.1:8765") {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[RustFetch IPC] Port 8765 bind error: {}", e);
                return;
            }
        };

        for mut request in server.incoming_requests() {
            let url = request.url().to_string();
            let method = request.method().as_str().to_uppercase();

            let cors_origin = Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap();
            let cors_methods = Header::from_bytes(&b"Access-Control-Allow-Methods"[..], &b"POST, GET, OPTIONS"[..]).unwrap();
            let cors_headers = Header::from_bytes(&b"Access-Control-Allow-Headers"[..], &b"Content-Type"[..]).unwrap();
            let content_type = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();

            if method == "OPTIONS" {
                let resp = Response::empty(200)
                    .with_header(cors_origin)
                    .with_header(cors_methods)
                    .with_header(cors_headers);
                let _ = request.respond(resp);
                continue;
            }

            if url == "/bring_to_front" {
                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                let resp = Response::from_string(r#"{"status":"focused"}"#)
                    .with_header(cors_origin)
                    .with_header(content_type);
                let _ = request.respond(resp);
                continue;
            }

            if url == "/add_download" && method == "POST" {
                let mut body = String::new();
                if request.as_reader().read_to_string(&mut body).is_ok() {
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                        let download_url = json.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let title = json.get("title").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let quality = json.get("quality").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let format_type = json.get("format_type").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let referer = json.get("referer").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let cookies = json.get("cookies").and_then(|v| v.as_str()).map(|s| s.to_string());

                        if !download_url.is_empty() {
                            if let Some(window) = app_handle.get_webview_window("main") {
                                let _ = window.unminimize();
                                let _ = window.show();
                                let _ = window.set_focus();
                            }

                            let _ = app_handle.emit("new-incoming-download", serde_json::json!({
                                "url": download_url,
                                "title": title,
                                "quality": quality,
                                "format_type": format_type,
                                "referer": referer,
                                "cookies": cookies
                            }));

                            let resp = Response::from_string(r#"{"status":"ok"}"#)
                                .with_header(cors_origin)
                                .with_header(content_type);
                            let _ = request.respond(resp);
                            continue;
                        }
                    }
                }
            }

            let resp = Response::empty(404).with_header(cors_origin);
            let _ = request.respond(resp);
        }
    });
}
