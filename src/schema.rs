//! Editor form. Visibility of every operation setting is derived from the
//! operation catalog so the form and the guest never disagree.

use serde_json::{Value, json};
use wormation_plugin_sdk::forms::{Field, dependent_option, option};

use crate::ops::{DEFAULT_OPERATION, DEFAULT_RESOURCE, OPERATIONS, Operation};

pub const KIND: &str = "adobecommerce.api";

pub const RESOURCES: &[(&str, &str)] = &[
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
            option("2", "Update (2)"),
            option("3", "Purchase (3)"),
            option("4", "Reimburse (4)"),
            option("5", "Refund (5)"),
            option("6", "Revert (6)"),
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

#[path = "pickers.rs"]
mod pickers;

pub fn resource_schema(resource: &str) -> Value {
    let mut form = config_schema();
    let fields = form["fields"].as_array_mut().unwrap();
    let scope = fields.remove(fields.len() - 2);
    fields.insert(2, scope);
    fields[0]["default"] = json!(resource);
    fields[0]["options"]
        .as_array_mut()
        .unwrap()
        .retain(|o| o["value"] == resource);
    let options = fields[1]["options"].as_array_mut().unwrap();
    options.retain(|o| o["parents"][0] == resource);
    let ids: Vec<_> = options.iter().map(|o| o["value"].clone()).collect();
    fields[1]["default"] = ids[0].clone();
    fields.retain_mut(|f| {
        if let Some(ops) = f
            .get_mut("showIf")
            .and_then(|v| v.get_mut("operation"))
            .and_then(Value::as_array_mut)
        {
            ops.retain(|op| ids.contains(op));
            !ops.is_empty()
        } else {
            true
        }
    });
    for f in fields {
        let help = match f["name"].as_str().unwrap() {
            "idType" => {
                "Entity ID is the internal number. Increment ID is the document number, including leading zeroes. Choose the mode before looking up an ID."
            }
            "id" if resource == "shipment" => {
                "For creation select the order. Otherwise use the document ID. Delete tracking number requires the track ID."
            }
            "id" if resource == "invoice" => {
                "Select an order to create an invoice. For other actions select the invoice."
            }
            "id" if resource == "company" => {
                "Choose a company for credit reads and history. For balance changes enter the credit profile ID. Role lookups return role IDs."
            }
            "id" if resource == "event" => {
                "Use the Adobe provider_id for reads and deletion. Deletion unregisters the provider in Commerce. Check its subscriptions first."
            }
            "hookName" => {
                "Use the exact hook_name. Unsubscribe requires a unique name across all batches."
            }
            "id" if resource == "purchaseOrderCart" => {
                "Enter the purchase order cart ID supplied by the B2B checkout."
            }
            "addressId" => "Use a saved customer address ID for the shipping estimate.",
            "code" if resource == "directory" => {
                "Choose a country or enter its two-letter code, such as DE."
            }
            "code" => {
                "Use the code of the selected website, store group or view. Its numeric ID is a separate value."
            }
            "layout" => {
                "Nested returns one hierarchy. Other options emit one item per website, store group or view."
            }
            "position" => "Sort position of the product within this category. The default is 0.",
            "storeId" => {
                "Filter orders by numeric store view ID. Store scope above controls the REST URL."
            }
            "redirectUrl" => {
                "Optional destination after the customer confirms the account. Use a URL on the shop."
            }
            "queryParams" => {
                "Add one name and value per parameter. Use plain names including any brackets. The node encodes them."
            }
            "includeConfig" => {
                "Include store configuration such as locale, currency and base URLs for each view."
            }
            "amount" => {
                "Enter a positive amount. The selected operation determines whether the balance increases or decreases."
            }
            "salesChannelType" => {
                "Use website for standard Magento inventory. Other channel types require shop support."
            }
            "csvData" => {
                "SaaS converts CSV to JSON before import. Use unique column names and the default multi-value and empty-value settings. PaaS uses the native CSV endpoint."
            }
            "emptyValueConstant" => {
                "Use this exact marker in the CSV to clear an existing attribute value."
            }
            "imagesFileDir" => {
                "Use an import directory readable by the shop server. Local files are not uploaded."
            }
            "restOutputMode" => {
                "Direct splits only top-level arrays. Split also expands items. Raw keeps the entire response together."
            }
            "outputMode" => {
                "Use one item per result for downstream steps. Whole response preserves the wrapper and metadata."
            }
            "id" => {
                "Use the selected operation’s ID. Type {entity_id} to read that field from each input row."
            }
            "sku" => {
                "Choose a product by name or enter its exact SKU. Use {sku} for the current input row."
            }
            "since" => {
                "Include records updated at or after this timestamp, in the shop API’s time zone."
            }
            "afterId" => {
                "Choose a sibling under the new parent. Enter 0 to move to the first position."
            }
            "depth" => "Number of category levels to load. Leave blank for the shop default.",
            "state" => {
                "The order lifecycle state, such as processing. A state can have multiple status codes."
            }
            "status" => "Use the shop’s status code, for example pending.",
            "orderId" => {
                "Filter by internal order entity ID, even when the displayed order number starts with zeros."
            }
            "shipItems" | "items" => {
                "For a partial action supply an array such as [{\"order_item_id\":1,\"qty\":1}]. Blank selects every eligible item."
            }
            "arguments" => {
                "Optional JSON object for the endpoint’s creation arguments, without an arguments wrapper."
            }
            "tracks" => {
                "Use a JSON array with carrier_code, title and track_number for each shipment track."
            }
            "online" | "capture" | "confirm" => {
                "This action can move money. Check the document and payment status before running or retrying."
            }
            "path" => {
                "Start with V1/. Omit the origin and store prefix. Define query parameters separately."
            }
            "scopeCode" => {
                "PaaS: blank inherits the connection; / removes scope; all selects all views. Leave blank for SaaS."
            }
            "salesChannelCode" => {
                "The picker lists website codes. For a custom channel enter its code directly."
            }
            "sort" => {
                "Comma-separated fields, for example created_at:DESC,entity_id:ASC. End with a unique key for stable paging."
            }
            "page" => "Pages start at 1. Return all pages always starts at page 1.",
            "pageSize" => {
                "Rows per request. Keep each response under 2 MiB. The worker allows 16 requests per run."
            }
            "returnAll" => "Fetch pages up to Maximum items. Keep total_count in Response fields.",
            "limit" => "Total rows to return across pages, subject to the worker request limit.",
            "data" if resource == "import" => {
                "Supply an array of row objects. All rows are sent together in one request."
            }
            "data" if resource == "rest" => {
                "JSON request body sent directly. Use {field} for each input row."
            }
            "behavior" => {
                "Replace and Delete can remove existing shop data. Test a small file on a disposable shop first."
            }
            "validationStrategy" => {
                "Stop on error halts validation. Skip error entries lets valid rows continue within the error allowance."
            }
            "multiValueSeparator" => {
                "Separates multiple values inside one CSV cell, for example several attribute options."
            }
            "creditOperationType" => {
                "Leave blank for the default credit allocation or purchase. Choose another type only for a matching ledger entry."
            }
            _ => continue,
        };
        f["description"] = json!(help);
    }
    form["lookups"] = pickers::routes(resource);
    form
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_nodes_partition_the_catalog() {
        let mut seen = std::collections::BTreeSet::new();
        for &(key, _) in RESOURCES {
            let form = resource_schema(key);
            let routes = form["lookups"].as_object().unwrap();
            println!(
                "{key}: {} bytes, {} routes",
                form.to_string().len(),
                routes.len()
            );
            assert!(routes.len() <= 16 && form.to_string().len() <= 32768);
            for op in form["fields"][1]["options"].as_array().unwrap() {
                let id = op["value"].as_str().unwrap();
                assert!(seen.insert(id.to_owned()));
                assert_eq!(crate::ops::find_operation(id).unwrap().resource(), key);
            }
        }
        assert_eq!(seen.len(), OPERATIONS.len());
    }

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
