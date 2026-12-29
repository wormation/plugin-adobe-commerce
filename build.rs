// Pre-render forms on the build machine. Constructing the same JSON in Wasm
// for every descriptor would spend the host's metadata fuel on serialization.
#[path = "src/ops/catalog.rs"]
mod ops;
#[path = "src/schema.rs"]
mod schema;

use std::{env, fs, path::PathBuf};

/// Shops use the same routes with an access token and with OAuth 1.0a. SDK 0.8
/// accepts one connection type per lookup, so add the second one after its
/// check. The host validates the final form when packing. Declare the list in
/// `pickers.rs` once the SDK supports it.
fn share_shop_lookups(schema: &mut serde_json::Value) {
    if let Some(routes) = schema.get_mut("lookups").and_then(|l| l.as_object_mut()) {
        for route in routes.values_mut().filter(|r| r["connection"] == "paas") {
            route["connection"] = serde_json::json!(["paas", "oauth1"]);
        }
    }
}

fn main() {
    let mut nodes = String::from("&[\n");
    let mut policies = String::new();
    let mut kinds = Vec::new();
    for (resource, label) in
        std::iter::once(&("api", "All operations (legacy)")).chain(schema::RESOURCES)
    {
        if cfg!(feature = "shared-provider-fixture") && *resource != "api" {
            continue;
        }
        let kind = format!("adobecommerce.{}", resource.to_ascii_lowercase());
        let form = if kind == schema::KIND {
            schema::config_schema()
        } else {
            schema::resource_schema(resource)
        };
        let mut schema =
            wormation_plugin_sdk::forms::schema(form).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let mut requires = vec!["http".to_owned(), "dependent-choices".into()];
        if let Some(routes) = schema["lookups"].as_object() {
            requires.extend(routes.keys().map(|name| format!("choices:{name}")));
        }
        share_shop_lookups(&mut schema);
        let text = schema.to_string();
        if *resource != "api" {
            let default = schema["fields"][1]["default"].as_str().unwrap();
            assert_eq!(ops::find_operation(default).unwrap().resource(), *resource);
        }
        assert!(text.len() <= 32768);
        nodes.push_str(&format!("({kind:?}, {resource:?}, {label:?}, {text:?}),\n"));
        policies.push_str(&format!(
            "[execution.{kind:?}]\nautomatic_retry = false\nrequires = {requires:?}\n\n"
        ));
        kinds.push(kind);
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("forms.rs"), nodes + "]").unwrap();
    fs::write(
        out.join("policies.toml"),
        format!("kinds = {kinds:?}\n{policies}"),
    )
    .unwrap();
}
