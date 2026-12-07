//! HTTP transport: `ureq` on native, browser `fetch` on wasm.
//! Both handle the `X-Transmission-Session-Id` handshake and Basic auth.

use crate::rpc::Connection;

#[cfg(not(target_arch = "wasm32"))]
pub fn rpc_call(
    conn: &Connection,
    session_id: &mut Option<String>,
    body: &str,
) -> Result<(u16, Option<String>, String), String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut sid = session_id.take();
    let (status, new_sid, text) = send(&agent, conn, sid.as_deref(), body)?;
    if status == 409 {
        // First contact: the daemon hands out its session id; retry with it.
        sid = new_sid;
        let (status, _resp_sid, text) = send(&agent, conn, sid.as_deref(), body)?;
        if status == 409 {
            return Err("Missing X-Transmission-Session-Id header".to_string());
        }
        // Keep the id we retried with: 2xx responses carry no session header.
        *session_id = sid.clone();
        return Ok((status, sid, text));
    }
    *session_id = sid;
    Ok((status, new_sid, text))
}

#[cfg(not(target_arch = "wasm32"))]
fn send(
    agent: &ureq::Agent,
    conn: &Connection,
    sid: Option<&str>,
    body: &str,
) -> Result<(u16, Option<String>, String), String> {
    let mut req = agent.post(&conn.url);
    req = req.header("Content-Type", "application/json");
    if let Some(auth) = auth_header(conn) {
        req = req.header("Authorization", &auth);
    }
    if let Some(sid) = sid {
        req = req.header("X-Transmission-Session-Id", sid);
    }
    let mut resp = req
        .send(body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status().as_u16();
    let sid = resp
        .headers()
        .get("x-transmission-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed to read response: {e}"))?;
    Ok((status, sid, text))
}

#[cfg(not(target_arch = "wasm32"))]
fn auth_header(conn: &Connection) -> Option<String> {
    if conn.username.is_empty() && conn.password.is_empty() {
        return None;
    }
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let creds = format!("{}:{}", conn.username, conn.password);
    Some(format!("Basic {}", STANDARD.encode(creds)))
}

#[cfg(target_arch = "wasm32")]
pub async fn rpc_call(
    conn: &Connection,
    session_id: &mut Option<String>,
    body: &str,
) -> Result<(u16, Option<String>, String), String> {
    let mut sid = session_id.take();
    let (status, new_sid, text) = fetch_once(conn, sid.as_deref(), body).await?;
    if status == 409 {
        sid = new_sid.or_else(|| {
            Some("Missing X-Transmission-Session-Id header".to_string())
        });
        let (status, _resp_sid, text) = fetch_once(conn, sid.as_deref(), body).await?;
        if status == 409 {
            return Err("Missing X-Transmission-Session-Id header".to_string());
        }
        // Keep the id we retried with: 2xx responses carry no session header.
        *session_id = sid.clone();
        return Ok((status, sid, text));
    }
    *session_id = sid;
    Ok((status, new_sid, text))
}

#[cfg(target_arch = "wasm32")]
async fn fetch_once(
    conn: &Connection,
    sid: Option<&str>,
    body: &str,
) -> Result<(u16, Option<String>, String), String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestInit, Response};

    let headers = Headers::new().map_err(|e| format!("Failed to create headers: {e:?}"))?;
    headers
        .set("Content-Type", "application/json")
        .map_err(|e| format!("Failed to set content type: {e:?}"))?;
    if let Some(auth) = auth_header(conn) {
        headers
            .set("Authorization", &auth)
            .map_err(|e| format!("Failed to set authorization: {e:?}"))?;
    }
    if let Some(sid) = sid {
        headers
            .set("X-Transmission-Session-Id", sid)
            .map_err(|e| format!("Failed to set session id: {e:?}"))?;
    }

    let init = RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers);
    init.set_body(&wasm_bindgen::JsValue::from_str(body));
    let req = Request::new_with_str_and_init(&conn.url, &init)
        .map_err(|e| format!("Failed to create request: {e:?}"))?;
    let resp_promise = web_sys::window()
        .ok_or_else(|| "No global window".to_string())?
        .fetch_with_request(&req);
    let resp = JsFuture::from(resp_promise)
        .await
        .map_err(|e| format!("Network error: {e:?}"))?
        .dyn_into::<Response>()
        .map_err(|_| "Unexpected response".to_string())?;

    let status = resp.status();
    let sid = resp
        .headers()
        .get("x-transmission-session-id")
        .ok()
        .flatten();
    let text_promise = resp.text().map_err(|e| format!("Failed to read body: {e:?}"))?;
    let text = JsFuture::from(text_promise)
        .await
        .map_err(|e| format!("Network error: {e:?}"))?
        .as_string()
        .ok_or_else(|| "Invalid response".to_string())?;
    Ok((status, sid, text))
}

#[cfg(target_arch = "wasm32")]
fn auth_header(conn: &Connection) -> Option<String> {
    if conn.username.is_empty() && conn.password.is_empty() {
        return None;
    }
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let creds = format!("{}:{}", conn.username, conn.password);
    Some(format!("Basic {}", STANDARD.encode(creds)))
}