use crate::ops::{OPERATIONS, Operation};
use serde_json::{Value, json};
use std::collections::BTreeMap;

// Endpoint, label, value, paged. Never offer an unrelated ID for a mutation.
type Source = (&'static str, &'static str, &'static str, bool);
const ORDERS: Source = ("orders", "increment_id", "entity_id", true);
const VIEWS: Source = ("store/storeViews", "name", "id", false);
const WEBSITES: Source = ("store/websites", "name", "id", false);
const CATEGORIES: Source = ("categories/list", "name", "id", true);

fn source(op: &Operation, field: &str) -> Option<Source> {
    let prefix = op.value.split_once('.')?.0;
    let code = |(path, label, _, paged): Source| (path, label, "code", paged);
    Some(match field {
        "scopeCode" => code(VIEWS),
        "storeId" => VIEWS,
        "websiteId" => WEBSITES,
        "salesChannelCode" => code(WEBSITES),
        "sku" => ("products", "name", "sku", true),
        "orderId" => ORDERS,
        "parentId" | "rootCategoryId" | "afterId" => CATEGORIES,
        "attributeCode" => (
            if prefix == "categoryAttribute" {
                "categories/attributes"
            } else {
                "products/attributes"
            },
            "default_frontend_label",
            "attribute_code",
            true,
        ),
        "hookName" => ("webhooks/list", "hook_name", "hook_name", false),
        "code" => match prefix {
            "country" | "region" => ("directory/countries", "full_name_english", "id", false),
            "website" => code(WEBSITES),
            "storeGroup" => ("store/storeGroups", "name", "code", false),
            _ => code(VIEWS),
        },
        "id" => match (op.document(), prefix) {
            (Some(path), _) => (path, "increment_id", "entity_id", true),
            (_, "website") => WEBSITES,
            (_, "storeGroup") => ("store/storeGroups", "name", "id", false),
            (_, "storeView") => VIEWS,
            (_, "category") => CATEGORIES,
            (_, "customer") => ("customers/search", "id", "id", true),
            (_, "customerGroup") => ("customerGroups/search", "code", "id", true),
            (_, "orderItem") => ("orders/items", "sku", "item_id", true),
            (_, "transaction") => ("transactions", "txn_id", "transaction_id", true),
            (_, "attributeSet") => (
                "eav/attribute-sets/list",
                "attribute_set_name",
                "attribute_set_id",
                true,
            ),
            (_, "stock") => ("inventory/stocks", "name", "stock_id", true),
            (_, "cart") => ("carts/search", "id", "id", true),
            (_, "taxClass") => ("taxClasses/search", "class_name", "class_id", true),
            (_, "companyRole") => ("company/role", "role_name", "id", true),
            (_, "company") | (_, "companyCredit")
                if prefix == "company"
                    || matches!(op.value, "companyCredit.get" | "companyCredit.history") =>
            {
                ("company", "company_name", "id", true)
            }
            (_, "eventProvider") => ("eventing/eventProvider", "label", "provider_id", false),
            _ => return None,
        },
        _ => return None,
    })
}

pub fn routes(resource: &str) -> Value {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for op in OPERATIONS.iter().filter(|o| o.resource() == resource) {
        for &field in op.params.iter().chain(op.extra).chain(&["scopeCode"]) {
            if let Some(src) = source(op, field) {
                groups.entry((field, src)).or_default().push(op.value);
            }
        }
    }
    let mut routes = json!({});
    for ((field, (path, label, id, paged)), ops) in groups {
        // Both shop connection types share one route and one approval.
        for connection in ["paas", "saas"] {
            let shop = connection == "paas";
            let scope = field == "scopeCode";
            if scope && !shop {
                continue;
            }
            let root = match (shop, scope) {
                (true, false) => "/rest/{scopeCode}/V1",
                (true, true) => "/rest/V1",
                _ => "/V1",
            };
            let mut d = json!({"target":field, "connection":if shop {json!(["paas", "oauth1"])} else {json!("saas")}, "when":{"operation":ops},
                "path":format!("{root}/{path}"),"items":if paged {"/items"} else {""},
                "label":[format!("/{label}")],"value":format!("/{id}")});
            if label != id {
                d["label"] = json!([format!("/{label}"), format!("/{id}")]);
                d["detail"] = d["value"].clone();
            }
            if !scope {
                d["scope"] = json!("scopeCode");
                if shop {
                    d["inherit"] = json!("store_code");
                }
            }
            if paged {
                d["page"] = json!({"param":"searchCriteria[currentPage]","size":"searchCriteria[pageSize]"});
            }
            if field == "afterId" {
                d["query"] = json!({
                    "searchCriteria[filter_groups][0][filters][0][field]":{"value":"parent_id"},
                    "searchCriteria[filter_groups][0][filters][0][value]":{"field":"parentId"}
                });
            }
            let key = format!("{connection}_{field}_{}", path.replace(['/', '-'], "_"));
            if id == "entity_id" && field == "id" {
                let mut increment = d.clone();
                increment["when"]["idType"] = json!(["increment"]);
                increment["value"] = json!("/increment_id");
                routes[format!("{key}_number")] = increment;
                d["when"]["idType"] = json!(["standard", "entity"]);
            }
            routes[key] = d;
        }
    }
    routes
}

#[test]
fn financial_and_shipping_ids_use_the_correct_collection() {
    for connection in ["paas", "saas"] {
        let provider = &routes("event")[format!("{connection}_id_eventing_eventProvider")];
        assert_eq!(provider["value"], "/provider_id");
        assert_eq!(provider["label"], json!(["/label", "/provider_id"]));
        let accepts = |resource, collection: &str, operation: &str| {
            routes(resource)[format!("{connection}_id_{collection}")]["when"]["operation"]
                .as_array()
                .unwrap()
                .iter()
                .any(|op| op == operation)
        };
        assert!(accepts("company", "company", "companyCredit.history"));
        assert!(!accepts("company", "company", "companyCredit.increase"));
        assert!(accepts("shipment", "orders", "shipment.create"));
        assert!(!accepts("shipment", "shipments", "shipment.create"));
        assert!(!accepts("shipment", "shipments", "shipment.deleteTrack"));
        assert!(accepts("invoice", "invoices_number", "invoice.refund"));
    }
}
