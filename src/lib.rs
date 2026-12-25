//! Wormation node for the Magento Open Source, Mage-OS and Adobe Commerce
//! REST API — a Rust port of the REST features of
//! [mage-remote-run](https://github.com/muench-dev/mage-remote-run).

pub mod client;
pub mod ops;
pub mod schema;
pub mod search;
mod telemetry;
pub mod template;

use serde_json::Value;
use wormation_plugin_sdk::guest_v3::{
    self as guest, Capability, Context, Descriptor, NodeError, NodeResult, Outcome, OutputItem,
    Source, host,
};

/// Sends requests through the Wormation host. The host enforces the approved
/// hosts and injects the selected HTTP credential (Bearer token or OAuth 2
/// client credentials) on the credential's origin.
struct HostTransport;

impl client::Transport for HostTransport {
    fn fetch(&mut self, request: client::Request) -> Result<client::Response, String> {
        let response = host::http_fetch(&host::HttpRequest {
            method: request.method,
            url: request.url,
            headers: request.headers,
            body: request.body,
            max_response_bytes: client::HTTP_BODY_LIMIT as u32,
            timeout_ms: 30_000,
        })?;
        Ok(client::Response {
            status: response.status,
            body: response.body,
        })
    }
}

struct AdobeCommerce;

impl guest::exports::wormation::node::node::Guest for AdobeCommerce {
    fn descriptors() -> Vec<Descriptor> {
        vec![Descriptor {
            kind: schema::KIND.into(),
            display_name: "Adobe Commerce".into(),
            category: "Integrations".into(),
            description: "Magento, Mage-OS and Adobe Commerce REST API: stores, customers, orders, invoices, refunds, shipments, transactions, products, categories, inventory, carts, tax, B2B, webhooks, events, imports and custom requests.".into(),
            icon: "plugin:commerce".into(),
            inputs: vec!["main".into()],
            outputs: vec!["main".into()],
            dynamic_outputs: false,
            automatic_retry: false,
            requires: vec![Capability::Http],
            config_schema: schema::config_schema().to_string(),
        }]
    }

    fn output_ports(_kind: String, _config: String) -> Vec<String> {
        vec!["main".into()]
    }

    fn execute(_kind: String, ctx: Context) -> Result<NodeResult, NodeError> {
        let config_value: Value = serde_json::from_str(&ctx.config)
            .map_err(|error| NodeError::Config(error.to_string()))?;
        let config = config_value
            .as_object()
            .ok_or_else(|| NodeError::Config("config must be a JSON object".into()))?;

        let items: Vec<Value> = match ctx.inputs.iter().find(|input| input.port == "main") {
            Some(main) => serde_json::from_str(&main.items)
                .map_err(|error| NodeError::Execution(error.to_string()))?,
            None => Vec::new(),
        };

        let mut output = Vec::new();
        ops::execute_with(config, &items, &mut HostTransport, |index, row| {
            output.push(Outcome::Item(OutputItem {
                port: "main".into(),
                item: row.to_string(),
                origin: index.map(|index| Source {
                    port: "main".into(),
                    index,
                }),
            }));
        })
        .map_err(|error| match error {
            ops::Error::Config(message) => NodeError::Config(message),
            ops::Error::Execution(message) => NodeError::Execution(message),
        })?;
        Ok(NodeResult::Output(output))
    }
}

guest::export_v3!(AdobeCommerce with_types_in guest);
