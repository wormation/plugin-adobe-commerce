//! A minimal Magento REST client over an abstract transport.
//!
//! In the WebAssembly component the transport is the Wormation host's
//! `http-fetch` import (which also injects the selected HTTP credential);
//! unit tests use an in-memory mock.

use serde_json::Value;

pub const HTTP_BODY_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait Transport {
    fn fetch(&mut self, request: Request) -> Result<Response, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// Magento Open Source, Mage-OS, Adobe Commerce on-premises or on Cloud
    /// infrastructure (PaaS): `<base>/rest[/<store>]/V1/...`.
    Paas,
    /// Adobe Commerce as a Cloud Service: `<base>/V1/...`.
    Saas,
}

#[derive(Debug)]
pub struct ApiError {
    /// HTTP status, or `None` when the request did not complete.
    pub status: Option<u16>,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status {
            Some(status) => write!(f, "Magento API error {status}: {}", self.message),
            None => write!(f, "Magento API request failed: {}", self.message),
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// Characters left unescaped by JavaScript's `encodeURIComponent`.
fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
        )
}

/// Percent-encodes a value like `encodeURIComponent`.
pub fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if is_unreserved(byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Encodes a query key, keeping the brackets Magento's `searchCriteria`
/// parameters use readable.
fn encode_query_key(key: &str) -> String {
    encode_component(key)
        .replace("%5B", "[")
        .replace("%5D", "]")
}

/// Renders Magento's `%1` / `%name` message parameters.
pub fn render_magento_message(body: &Value) -> Option<String> {
    let mut message = body.get("message")?.as_str()?.to_owned();
    match body.get("parameters") {
        Some(Value::Array(list)) => {
            for (index, value) in list.iter().enumerate().rev() {
                let text = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                message = message.replace(&format!("%{}", index + 1), &text);
            }
        }
        Some(Value::Object(map)) => {
            for (key, value) in map {
                let text = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                message = message.replace(&format!("%{key}"), &text);
            }
        }
        _ => {}
    }
    Some(message)
}

pub struct Client<'t, T: Transport> {
    base: String,
    transport: &'t mut T,
    pub requests: usize,
}

impl<'t, T: Transport> Client<'t, T> {
    /// Builds the REST base from the instance URL. For PaaS an optional store
    /// code selects the store scope (`rest/<store>/V1`).
    pub fn new(
        base_url: &str,
        platform: Platform,
        store_code: Option<&str>,
        transport: &'t mut T,
    ) -> Result<Self, String> {
        let trimmed = base_url.trim().trim_end_matches('/');
        let lower = trimmed.to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://")) {
            return Err("the connection Service URL must start with https:// (or http://)".into());
        }
        let host_part = &trimmed[trimmed.find("://").map_or(0, |i| i + 3)..];
        if host_part.is_empty() || host_part.starts_with('/') {
            return Err("the connection Service URL must contain a host name".into());
        }
        if trimmed.contains(['?', '#'])
            || host_part.split('/').next().is_some_and(|h| h.contains('@'))
        {
            return Err(
                "the connection Service URL must not contain credentials, a query or a fragment"
                    .into(),
            );
        }
        let base = match platform {
            Platform::Saas => trimmed.to_owned(),
            Platform::Paas => {
                let root = trimmed
                    .strip_suffix("/rest")
                    .or_else(|| trimmed.strip_suffix("/REST"))
                    .unwrap_or(trimmed);
                match store_code.map(str::trim).filter(|code| !code.is_empty()) {
                    Some(code) => {
                        if !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                            return Err(
                                "the store code may only contain letters, digits and underscores"
                                    .into(),
                            );
                        }
                        format!("{root}/rest/{code}")
                    }
                    None => format!("{root}/rest"),
                }
            }
        };
        Ok(Self {
            base,
            transport,
            requests: 0,
        })
    }

    pub fn url(&self, endpoint: &str, query: &[(String, String)]) -> String {
        let mut url = format!("{}/{}", self.base, endpoint.trim_start_matches('/'));
        if !query.is_empty() {
            let encoded: Vec<String> = query
                .iter()
                .map(|(key, value)| {
                    format!("{}={}", encode_query_key(key), encode_component(value))
                })
                .collect();
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&encoded.join("&"));
        }
        url
    }

    pub fn request(
        &mut self,
        method: &str,
        endpoint: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> ApiResult<Value> {
        let mut headers = vec![
            ("accept".to_owned(), "application/json".to_owned()),
            (
                "user-agent".to_owned(),
                concat!("wormation-adobe-commerce/", env!("CARGO_PKG_VERSION")).to_owned(),
            ),
        ];
        let body = match body {
            Some(value) => {
                headers.push(("content-type".to_owned(), "application/json".to_owned()));
                let bytes = serde_json::to_vec(value).map_err(|error| ApiError {
                    status: None,
                    message: error.to_string(),
                })?;
                if bytes.len() > HTTP_BODY_LIMIT {
                    return Err(ApiError {
                        status: None,
                        message: format!(
                            "encoded request is {} bytes (maximum 2 MiB); reduce the payload or split the import",
                            bytes.len()
                        ),
                    });
                }
                Some(bytes)
            }
            None => None,
        };
        let request = Request {
            method: method.to_owned(),
            url: self.url(endpoint, query),
            headers,
            body,
        };
        // For "not found" errors, name the called address (without the query,
        // which can hold filter values) so a wrong host or path is obvious.
        let called = format!("{method} {}", self.url(endpoint, &[]));
        self.requests += 1;
        let response = self.transport.fetch(request).map_err(|message| ApiError {
            status: None,
            message,
        })?;
        let text = String::from_utf8_lossy(&response.body);
        let parsed = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.clone().into_owned()))
        };
        if (200..300).contains(&response.status) {
            Ok(parsed)
        } else {
            let message = render_magento_message(&parsed).unwrap_or_else(|| match &parsed {
                Value::Null => "empty response".to_owned(),
                Value::String(text) => text.chars().take(500).collect(),
                other => other.to_string(),
            });
            let message = if response.status == 404 {
                format!("{message} ({called})")
            } else {
                message
            };
            Err(ApiError {
                status: Some(response.status),
                message,
            })
        }
    }

    pub fn get(&mut self, endpoint: &str, query: &[(String, String)]) -> ApiResult<Value> {
        self.request("GET", endpoint, query, None)
    }

    pub fn post(&mut self, endpoint: &str, body: &Value) -> ApiResult<Value> {
        self.request("POST", endpoint, &[], Some(body))
    }

    pub fn put(&mut self, endpoint: &str, body: &Value) -> ApiResult<Value> {
        self.request("PUT", endpoint, &[], Some(body))
    }

    pub fn delete(&mut self, endpoint: &str) -> ApiResult<Value> {
        self.request("DELETE", endpoint, &[], None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Fixed(u16, &'static str, Vec<Request>);
    impl Transport for Fixed {
        fn fetch(&mut self, request: Request) -> Result<Response, String> {
            self.2.push(request);
            Ok(Response {
                status: self.0,
                body: self.1.as_bytes().to_vec(),
            })
        }
    }

    #[test]
    fn builds_paas_and_saas_urls() {
        let mut t = Fixed(200, "", vec![]);
        let c = Client::new("https://shop.test/", Platform::Paas, None, &mut t).unwrap();
        assert_eq!(c.url("V1/orders", &[]), "https://shop.test/rest/V1/orders");
        let c = Client::new(
            "https://shop.test/rest",
            Platform::Paas,
            Some("default"),
            &mut t,
        )
        .unwrap();
        assert_eq!(
            c.url("/V1/orders", &[]),
            "https://shop.test/rest/default/V1/orders"
        );
        let c = Client::new(
            "https://na1.api.commerce.adobe.com/TENANT",
            Platform::Saas,
            Some("x"),
            &mut t,
        )
        .unwrap();
        assert_eq!(
            c.url(
                "V1/products",
                &[
                    ("searchCriteria[pageSize]".into(), "20".into()),
                    ("q".into(), "a b&c/%".into())
                ]
            ),
            "https://na1.api.commerce.adobe.com/TENANT/V1/products?searchCriteria[pageSize]=20&q=a%20b%26c%2F%25"
        );
    }

    #[test]
    fn rejects_invalid_base_urls() {
        let mut t = Fixed(200, "", vec![]);
        for bad in [
            "shop.test",
            "ftp://shop.test",
            "https://",
            "https://u:p@shop.test",
            "https://shop.test?x=1",
        ] {
            assert!(
                Client::new(bad, Platform::Paas, None, &mut t).is_err(),
                "{bad}"
            );
        }
        assert!(Client::new("https://shop.test", Platform::Paas, Some("de/../x"), &mut t).is_err());
    }

    #[test]
    fn maps_magento_errors() {
        let mut t = Fixed(
            404,
            r#"{"message":"The \"%1\" product with \"%2\" wasn't found.","parameters":["sku","X"]}"#,
            vec![],
        );
        let mut c = Client::new("https://shop.test", Platform::Paas, None, &mut t).unwrap();
        let error = c.get("V1/products/X", &[]).unwrap_err();
        assert_eq!(error.status, Some(404));
        assert_eq!(
            error.to_string(),
            "Magento API error 404: The \"sku\" product with \"X\" wasn't found. (GET https://shop.test/rest/V1/products/X)"
        );

        let named = json!({"message": "No such entity with %fieldName = %fieldValue", "parameters": {"fieldName": "id", "fieldValue": 7}});
        assert_eq!(
            render_magento_message(&named).unwrap(),
            "No such entity with id = 7"
        );
    }

    #[test]
    fn sends_json_bodies_and_parses_scalars() {
        let mut t = Fixed(200, "true", vec![]);
        let mut c = Client::new("https://shop.test", Platform::Paas, None, &mut t).unwrap();
        assert_eq!(c.post("V1/orders/1/hold", &json!({})).unwrap(), json!(true));
        let sent = &t.2[0];
        assert_eq!(sent.method, "POST");
        assert_eq!(sent.body.as_deref(), Some(&b"{}"[..]));
        assert!(
            sent.headers
                .contains(&("content-type".into(), "application/json".into()))
        );
    }
}
