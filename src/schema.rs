//! Editor form. Visibility of every operation setting is derived from the
//! operation catalog so the form and the guest never disagree.

use serde_json::{Value, json};
use wormation_plugin_sdk::forms::{Field, dependent_option, option};

use crate::ops::{DEFAULT_OPERATION, DEFAULT_RESOURCE, OPERATIONS, Operation};

pub const KIND: &str = "adobecommerce.api";

const RESOURCES: &[(&str, &str)] = &[
    ("product", "Products"),
    ("attribute", "Product attributes"),
    ("category", "Categories"),
    ("inventory", "Inventory (MSI)"),
    ("customer", "Customers"),
    ("cart", "Carts (quotes)"),
    ("order", "Orders"),
    ("invoice", "Invoices"),
    ("creditMemo", "Credit memos"),
    ("shipment", "Shipments"),
    ("transaction", "Transactions"),
    ("company", "B2B companies"),
    ("purchaseOrderCart", "B2B purchase order carts"),
    ("website", "Websites"),
    ("store", "Stores"),
    ("storeGroup", "Store groups"),
    ("storeView", "Store views"),
    ("directory", "Countries and currencies"),
    ("taxClass", "Tax classes"),
    ("import", "Imports"),
    ("webhook", "Webhooks"),
    ("event", "Adobe I/O Events"),
    ("connection", "Connection and modules"),
    ("rest", "REST"),
];

fn operation_option(op: &Operation) -> Value {
    let aliases: &[&str] = match op.value {
        "rest.request" => &["HTTP", "API"],
        "order.get" | "order.search" => &["order number"],
        "product.media" => &["images", "gallery"],
        "sourceSelectionAlgorithm.list" => &["SSA"],
        id if id.starts_with("cart.") => &["quote"],
        _ => &[],
    };
    let action = op
        .label
        .split_once(": ")
        .map_or(op.label, |(_, action)| action);
    dependent_option(op.value, action, &[op.resource()], aliases)
}

/// Operations that use a setting.
fn operations_using(name: &str) -> Vec<&'static str> {
    OPERATIONS
        .iter()
        .filter(|op| op.uses(name))
        // Custom requests only read outputMode for saved legacy configs.
        .filter(|op| !(name == "outputMode" && op.value == "rest.request"))
        .map(|op| op.value)
        .collect()
}

fn field(name: &str, label: &str, kind: &str, default: Value) -> Field {
    let field = Field::new(name, label, kind);
    // Omit redundant blank text to stay within the host's 32 KiB limit.
    // The ID controls visibility of email/websiteId; selects need their default.
    if default == "" && name != "id" && kind != "select" {
        field
    } else {
        field.default_value(default)
    }
}

/// Settings shown for the operations that use them.
fn operation_fields() -> Vec<Field> {
    vec![
        field("method", "HTTP method", "select", json!("GET")).options(vec![
            option("GET", "GET"),
            option("POST", "POST"),
            option("PUT", "PUT"),
            option("DELETE", "DELETE"),
            option("PATCH", "PATCH"),
        ]),
        field(
            "path",
            "Path relative to REST base",
            "string",
            json!("V1/store/storeViews"),
        )
        .placeholder("V1/products/{sku}"),
        Field::query_parameters("queryParams").default_value(json!([])),
        field("idType", "Identifier", "select", json!("standard")).options(vec![
            option(
                "standard",
                "Default (entity ID; order/shipment get allows fallback)",
            ),
            option("entity", "Entity ID"),
            option("increment", "Increment ID (keep leading zeros)"),
        ]),
        field("code", "Code", "string", json!("")),
        field(
            "includeConfig",
            "Include configurations",
            "boolean",
            json!(false),
        ),
        field(
            "includeInactive",
            "Include inactive views",
            "boolean",
            json!(false),
        ),
        field("includeAdmin", "Include admin", "boolean", json!(false)),
        field("layout", "Hierarchy output", "select", json!("nested")).options(vec![
            option("nested", "Nested hierarchy"),
            option("website", "Per website"),
            option("group", "Per store group"),
            option("view", "Per view"),
        ]),
        field("depth", "Tree depth", "string", json!("")),
        field("rootCategoryId", "Root category ID", "string", json!("")),
        field("parentId", "New parent ID", "string", json!("")),
        field("afterId", "After category ID", "string", json!("")),
        field("position", "Product position", "string", json!("0")),
        field("state", "Order state", "string", json!("")),
        field("since", "Since (YYYY-MM-DD HH:MM:SS)", "string", json!("")),
        field("orderId", "Filter by order ID", "string", json!("")),
        field(
            "items",
            "Items (JSON array; blank = all eligible)",
            "code",
            json!(""),
        ),
        field(
            "arguments",
            "Creation arguments (JSON object)",
            "code",
            json!(""),
        ),
        field("capture", "Capture payment now", "boolean", json!(false)),
        field(
            "online",
            "Refund via payment provider",
            "boolean",
            json!(false),
        ),
        Field::switch("confirm", "Confirm financial action (check before rerun)")
            .default_value(false),
        field("id", "ID", "string", json!("")).placeholder("42 or {entity_id}"),
        field("sku", "SKU", "string", json!("")).placeholder("24-MB01 or {sku}"),
        field("attributeCode", "Attribute code", "string", json!("")).placeholder("color"),
        field("query", "Search query", "string", json!("")),
        field("hookName", "Webhook name", "string", json!("")),
        field(
            "email",
            "Email (when no customer ID is set)",
            "string",
            json!(""),
        ),
        field(
            "websiteId",
            "Website ID (when no customer ID is set)",
            "string",
            json!("1"),
        ),
        field("redirectUrl", "Redirect URL", "string", json!("")),
        field("status", "Status", "string", json!("")).placeholder("pending"),
        field("customerEmail", "Customer email", "string", json!("")),
        field("storeId", "Store ID", "string", json!("")),
        field("dateFrom", "Created from", "string", json!("")).placeholder("2026-01-01 00:00:00"),
        field("dateTo", "Created to", "string", json!("")).placeholder("2026-12-31 23:59:59"),
        field("comment", "Comment", "text", json!("")),
        field("notify", "Notify customer", "boolean", json!(false)),
        field(
            "visibleOnFront",
            "Visible on storefront",
            "boolean",
            json!(false),
        ),
        field(
            "appendComment",
            "Append comment to email",
            "boolean",
            json!(false),
        ),
        field(
            "shipItems",
            "Items to ship (blank ships all)",
            "code",
            json!(""),
        )
        .placeholder(r#"[{"order_item_id":1,"qty":1}]"#),
        field("tracks", "Tracking numbers", "code", json!(""))
            .placeholder(r#"[{"carrier_code":"ups","title":"UPS","track_number":"1Z"}]"#),
        field("carrierCode", "Carrier code", "string", json!("")).placeholder("ups"),
        field("trackTitle", "Carrier title", "string", json!("")),
        field("trackNumber", "Tracking number", "string", json!("")),
        field(
            "salesChannelType",
            "Sales channel type",
            "string",
            json!("website"),
        ),
        field(
            "salesChannelCode",
            "Sales channel code",
            "string",
            json!(""),
        )
        .placeholder("base"),
        field("amount", "Amount", "string", json!("")),
        field(
            "currency",
            "Currency (empty uses the credit currency)",
            "string",
            json!(""),
        ),
        field("creditOperationType", "Operation type", "select", json!("")).options(vec![
            option("", "Default (Allocate / Purchase)"),
            option("1", "Allocate (1)"),
            option("2", "Reimburse (2)"),
            option("3", "Purchase (3)"),
            option("4", "Refund (4)"),
            option("5", "Revert (5)"),
            option("6", "Currency update (6)"),
        ]),
        field(
            "purchaseOrder",
            "Purchase order number",
            "string",
            json!(""),
        ),
        field("addressId", "Customer address ID", "string", json!("")),
        field("importSource", "Rows to import", "select", json!("items")).options(vec![
            option("items", "All input items (one request)"),
            option("data", "Data field"),
        ]),
        field(
            "entityType",
            "Entity type",
            "select",
            json!("catalog_product"),
        )
        .options(vec![
            option("catalog_product", "Products"),
            option("advanced_pricing", "Advanced pricing"),
            option(
                "customer_composite",
                "Customers and addresses (single file)",
            ),
            option("customer", "Customers main file"),
            option("customer_address", "Customer addresses"),
            option("customer_finance", "Customer finances"),
            option("stock_sources", "Stock sources"),
        ]),
        field(
            "behavior",
            "Import action on matching rows",
            "select",
            json!("append"),
        )
        .options(vec![
            option("append", "Add/Update"),
            option("replace", "Replace"),
            option("delete_entity", "Delete"),
        ]),
        field(
            "validationStrategy",
            "Validation strategy",
            "select",
            json!("validation-stop-on-errors"),
        )
        .options(vec![
            option("validation-stop-on-errors", "Stop on error"),
            option("validation-skip-errors", "Skip error entries"),
        ]),
        field(
            "allowedErrorCount",
            "Allowed errors (0–1000000)",
            "number",
            json!(10),
        ),
        field("csvData", "CSV with header (plain text)", "code", json!(""))
            .placeholder("sku,price\nMH01,34"),
        field("fieldSeparator", "Field separator", "string", json!(",")),
        field(
            "multiValueSeparator",
            "Multiple value separator",
            "string",
            json!(","),
        ),
        field(
            "emptyValueConstant",
            "Marker to clear an attribute",
            "string",
            json!("__EMPTY__VALUE__"),
        ),
        field(
            "imagesFileDir",
            "Image directory on shop server",
            "string",
            json!(""),
        ),
        field("data", "Data (JSON)", "code", json!(""))
            .description("Use {field} per item. Omit the entity wrapper for sales saves."),
        field("filters", "Filters", "text", json!(""))
            .description("Lines use AND; || means OR. sku~MH* matches the prefix MH."),
        field("sort", "Sort", "string", json!("")).placeholder("created_at:DESC, entity_id"),
        field(
            "returnAll",
            "Return all pages from page 1",
            "boolean",
            json!(false),
        ),
        field("limit", "Maximum items (1–100000)", "number", json!(1000)),
        field("page", "Page (1–1000000)", "number", json!(1)),
        field("pageSize", "Page size (1–10000)", "number", json!(20)),
        field("fields", "Response fields", "string", json!("")).description(
            "Limit the reply: items[sku,name],total_count. Keep total_count for paging.",
        ),
        field("outputMode", "Output", "select", json!("split")).options(vec![
            option("split", "One item per result"),
            option("raw", "Whole response as one item"),
        ]),
        field("restOutputMode", "Output", "select", json!("direct")).options(vec![
            option("direct", "Direct data (split top-level arrays)"),
            option("split", "Split results (including nested items)"),
            option("raw", "Whole parsed response as one item"),
        ]),
    ]
}

pub fn config_schema() -> Value {
    let mut fields = vec![
        Field::resource(
            RESOURCES
                .iter()
                .map(|(key, label)| option(key, label))
                .collect(),
        )
        .default_value(DEFAULT_RESOURCE)
        .required(true)
        .searchable()
        .render(),
        Field::operation(OPERATIONS.iter().map(operation_option).collect())
            .depends_on("resource")
            .default_value(DEFAULT_OPERATION)
            .required(true)
            .searchable()
            .render(),
    ];
    for setting in operation_fields() {
        let operations = operations_using(setting.name());
        let setting = match setting.name() {
            "limit" => setting.when("returnAll", &["true"]),
            "email" | "websiteId" => setting.when("id", &[""]),
            _ => setting,
        };
        let mut field = setting.when("operation", &operations).render();
        if field["name"] == "confirm" {
            // Clear a previous financial confirmation on a deliberate operation change.
            field["confirmationFor"] = json!("operation");
        }
        fields.push(field);
    }
    fields.push(
        field("scopeCode", "Store scope (PaaS)", "string", json!(""))
            .description("Blank inherits the connection; / removes scope; all selects all views.")
            .render(),
    );
    fields.push(
        field(
            "executeOnce",
            "Run once (ignore additional input items)",
            "boolean",
            json!(false),
        )
        .render(),
    );
    let mut schema = json!({});
    schema["fields"] = Value::Array(fields);
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operations_are_filtered_by_resource() {
        let schema = config_schema();
        let resource = &schema["fields"][0];
        let selector = &schema["fields"][1];
        assert_eq!(resource["name"], "resource");
        assert_eq!(resource["default"], "product");
        assert_eq!(selector["name"], "operation");
        assert_eq!(selector["default"], "product.list");
        assert_eq!(selector["dependsOn"], "resource");
        for field in [resource, selector] {
            assert_eq!(field["required"], true);
            assert_eq!(field["searchable"], true);
            assert_eq!(field["runtimeExpression"], false);
        }
        let options = selector["options"].as_array().unwrap();
        assert_eq!(options.len(), OPERATIONS.len());
        for (choice, op) in options.iter().zip(OPERATIONS) {
            assert_eq!(choice["value"], op.value);
            assert_eq!(choice["parents"], json!([op.resource()]));
        }
        for (key, _) in RESOURCES {
            let mut labels = std::collections::HashSet::new();
            for choice in options.iter().filter(|o| o["parents"][0] == *key) {
                assert!(
                    labels.insert(&choice["label"]),
                    "duplicate {key} action: {choice}"
                );
            }
            assert!(!labels.is_empty(), "empty resource {key}");
        }
        let carts = options.iter().find(|o| o["value"] == "cart.list").unwrap();
        assert_eq!(carts["aliases"], json!(["quote"]));
    }

    #[test]
    fn financial_confirmation_is_tied_to_the_selected_operation() {
        let schema = config_schema();
        let confirm = schema["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == "confirm")
            .unwrap();
        assert_eq!(confirm["default"], false);
        assert_eq!(confirm["confirmationFor"], "operation");
        let actions = confirm["showIf"]["operation"].as_array().unwrap();
        assert!(actions.contains(&json!("invoice.capture")));
        assert!(actions.contains(&json!("order.refund")));
        assert!(!actions.contains(&json!("order.list")));
    }

    #[test]
    fn schema_is_valid_and_small_enough() {
        // Keep the full catalogue check out of the fuel-limited descriptors export.
        let schema = config_schema();
        let text = schema.to_string();
        println!("Adobe Commerce form: {} bytes", text.len());
        assert!(text.len() < 32 * 1024, "form is {} bytes", text.len());
        let schema = wormation_plugin_sdk::forms::schema(schema).unwrap();
        let fields = schema["fields"].as_array().unwrap();
        let mut names = std::collections::HashSet::new();
        for field in fields {
            let name = field["name"].as_str().unwrap();
            assert!(names.insert(name), "duplicate field {name}");
            assert!(!field["type"].as_str().unwrap().is_empty());
            if let Some(show_if) = field.get("showIf")
                && let Some(ops) = show_if.get("operation")
            {
                assert!(!ops.as_array().unwrap().is_empty(), "{name} is never shown");
            }
        }
    }

    #[test]
    fn custom_output_is_scoped_to_rest_requests() {
        let schema = config_schema();
        let fields = schema["fields"].as_array().unwrap();
        let field = |name| fields.iter().find(|f| f["name"] == name).unwrap();
        let custom = field("restOutputMode");
        assert_eq!(custom["showIf"]["operation"], json!(["rest.request"]));
        assert_eq!(custom["default"], "direct");
        let list = field("outputMode");
        assert_eq!(list["default"], "split");
        let operations = list["showIf"]["operation"].as_array().unwrap();
        assert!(operations.contains(&json!("order.list")));
        assert!(!operations.contains(&json!("rest.request")));
        for (field, allowed) in [
            (custom, vec!["direct", "split", "raw"]),
            (list, vec!["split", "raw"]),
        ] {
            let values: Vec<_> = field["options"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| o["value"].as_str().unwrap())
                .collect();
            assert_eq!(values, allowed);
        }
    }

    #[test]
    fn every_operation_setting_has_a_field() {
        let names: Vec<String> = config_schema()["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap().to_owned())
            .collect();
        for op in OPERATIONS {
            for param in op.params.iter().chain(op.extra) {
                assert!(
                    names.iter().any(|n| n == param),
                    "{} uses undeclared {param}",
                    op.value
                );
            }
        }
    }
}
