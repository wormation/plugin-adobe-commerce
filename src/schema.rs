//! Editor form. Visibility of every operation setting is derived from the
//! operation catalog so the form and the guest never disagree.

use serde_json::{Value, json};
use wormation_plugin_sdk::forms::{Field, option};

use crate::ops::OPERATIONS;

pub const KIND: &str = "adobecommerce.api";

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
    Field::new(name, label, kind).default_value(default)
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
            "Endpoint path",
            "string",
            json!("V1/store/storeViews"),
        )
        .placeholder("V1/products/{sku}"),
        field("queryParams", "Query parameters", "keyValue", json!([])),
        field("idType", "Identifier", "select", json!("standard")).options(vec![
            option(
                "standard",
                "Default (entity ID; order/shipment get allows fallback)",
            ),
            option("entity", "Entity ID"),
            option("increment", "Increment ID"),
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
        field("since", "Updated since", "string", json!("")),
        field("orderId", "Filter by order ID", "string", json!("")),
        field(
            "items",
            "Document items (JSON array; blank for all)",
            "code",
            json!(""),
        ),
        field(
            "arguments",
            "Document arguments (JSON object)",
            "code",
            json!(""),
        ),
        field("capture", "Capture payment", "boolean", json!(false)),
        field("online", "Refund online", "boolean", json!(false)),
        field(
            "confirm",
            "Confirm financial action",
            "boolean",
            json!(false),
        ),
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
            "Items to ship (JSON array, empty ships all)",
            "code",
            json!(""),
        )
        .placeholder(r#"[{"order_item_id": 1, "qty": 1}]"#),
        field("tracks", "Tracking numbers (JSON array)", "code", json!(""))
            .placeholder(r#"[{"carrier_code": "ups", "title": "UPS", "track_number": "1Z..."}]"#),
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
        field("behavior", "Import behavior", "select", json!("append")).options(vec![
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
            "Allowed error count",
            "number",
            json!(10),
        ),
        field("csvData", "CSV data", "code", json!(""))
            .placeholder("sku,name,price\n24-MB01,Joust Duffle Bag,34"),
        field("fieldSeparator", "Field separator", "string", json!(",")),
        field(
            "multiValueSeparator",
            "Multiple value separator",
            "string",
            json!(","),
        ),
        field(
            "emptyValueConstant",
            "Empty attribute value constant",
            "string",
            json!("__EMPTY__VALUE__"),
        ),
        field(
            "imagesFileDir",
            "Images file directory",
            "string",
            json!(""),
        ),
        field("data", "Data (JSON)", "code", json!(""))
            .placeholder(r#"{"firstname": "{first_name}", "lastname": "Doe"}"#),
        field(
            "filters",
            "Filters (one group per line, || for OR)",
            "text",
            json!(""),
        )
        .placeholder("status=pending || status=processing\ngrand_total>=100\nsku~MH*"),
        field("sort", "Sort", "string", json!("")).placeholder("created_at:DESC, entity_id"),
        field("returnAll", "Return all pages", "boolean", json!(false)),
        field("limit", "Maximum items (return all)", "number", json!(1000)),
        field("page", "Page", "number", json!(1)),
        field("pageSize", "Page size", "number", json!(20)),
        field("fields", "Response fields", "string", json!(""))
            .placeholder("items[sku,name,price],total_count"),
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
        Field::select(
            "operation",
            "Operation",
            OPERATIONS
                .iter()
                .map(|op| option(op.value, op.label))
                .collect(),
        )
        .default_value("product.list")
        .render(),
    ];
    for setting in operation_fields() {
        let operations = operations_using(setting.name());
        let setting = match setting.name() {
            "limit" => setting.when("returnAll", &["true"]),
            "email" | "websiteId" => setting.when("id", &[""]),
            _ => setting,
        };
        fields.push(setting.when("operation", &operations).render());
    }
    fields.push(
        field("scopeCode", "Store scope (PaaS)", "string", json!(""))
            .placeholder("Blank: connection; /: default; all; or {store_code}")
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
    fn schema_is_valid_and_small_enough() {
        // Keep the full catalogue check out of the fuel-limited descriptors export.
        let schema = wormation_plugin_sdk::forms::schema(config_schema()).unwrap();
        let text = schema.to_string();
        assert!(text.len() < 32 * 1024, "form is {} bytes", text.len());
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
