// Pre-render forms on the build machine. Constructing the same JSON in Wasm
// for every descriptor would spend the host's metadata fuel on serialization.
#[path = "src/ops/catalog.rs"]
mod ops;
#[path = "src/schema.rs"]
mod schema;

use std::{env, fs, path::PathBuf};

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
        let schema =
            wormation_plugin_sdk::forms::schema(form).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let mut requires = vec!["http".to_owned(), "dependent-choices".into()];
        if let Some(routes) = schema["lookups"].as_object() {
            requires.extend(routes.keys().map(|name| format!("choices:{name}")));
        }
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
