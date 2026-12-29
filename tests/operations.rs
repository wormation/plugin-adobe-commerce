//! Drives every operation against an in-memory Magento mock and checks the
//! HTTP requests sent and the items produced.

use std::collections::VecDeque;

use guest::client::{Request, Response, Transport};
use guest::ops::{self, Error, OPERATIONS};
use serde_json::{Map, Value, json};

const BASE: &str = "https://shop.test/rest/";

#[derive(Default)]
struct Mock {
    /// (method, path prefix after the REST base, status, body) consumed in order.
    routes: VecDeque<(&'static str, String, u16, Value)>,
    sent: Vec<Request>,
}

impl Mock {
    fn on(mut self, method: &'static str, path: &str, status: u16, body: Value) -> Self {
        self.routes
            .push_back((method, path.to_owned(), status, body));
        self
    }
}

impl Transport for Mock {
    fn fetch(&mut self, request: Request) -> Result<Response, String> {
        let (method, path, status, body) = self
            .routes
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected request {} {}", request.method, request.url));
        let actual = request
            .url
            .strip_prefix(BASE)
            .expect("REST base")
            .to_owned();
        let actual_path = actual.split('?').next().unwrap();
        assert_eq!(
            (request.method.as_str(), actual_path),
            (method, path.as_str()),
            "request {}",
            request.url
        );
        self.sent.push(request);
        let body = match body {
            Value::Null => Vec::new(),
            other => other.to_string().into_bytes(),
        };
        Ok(Response { status, body })
    }
}

fn config(operation: &str, extra: Value) -> Map<String, Value> {
    // `credential` is the connection data Wormation passes for the selected
    // credential (origin and public fields), never its secrets.
    let mut map = json!({
        "credential": {"origin": "https://shop.test", "fields": {"platform": "paas"}},
        "operation": operation
    })
    .as_object()
    .unwrap()
    .clone();
    if let Some(op) = ops::find_operation(operation) {
        map.insert("resource".into(), json!(op.resource()));
    }
    map.extend(extra.as_object().unwrap().clone());
    map
}

fn run(operation: &str, extra: Value, items: Value, mock: &mut Mock) -> Result<Vec<Value>, Error> {
    let items = items.as_array().unwrap().clone();
    let result = ops::execute(&config(operation, extra), &items, mock);
    if result.is_ok() {
        assert!(
            mock.routes.is_empty(),
            "unused mock routes for {operation}: {:?}",
            mock.routes
        );
    }
    result
}

fn query(request: &Request) -> Vec<(String, String)> {
    let Some((_, query)) = request.url.split_once('?') else {
        return Vec::new();
    };
    query
        .split('&')
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (key.to_owned(), decode(value))
        })
        .collect()
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&value[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn param<'a>(request: &Request, params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let _ = request;
    params
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn body(request: &Request) -> Value {
    serde_json::from_slice(request.body.as_deref().unwrap()).unwrap()
}

fn page(items: Value, total: u64) -> Value {
    json!({"items": items, "total_count": total, "search_criteria": {}})
}

#[test]
fn categories_and_attributes() {
    for (op, path, response) in [
        (
            "category.list",
            "V1/categories/list",
            page(json!([{"id":7}]), 1),
        ),
        (
            "categoryAttribute.list",
            "V1/categories/attributes",
            page(json!([{"id":7}]), 1),
        ),
        ("category.get", "V1/categories/7", json!({"id":7})),
        ("category.tree", "V1/categories", json!({"id":7})),
        (
            "category.products",
            "V1/categories/7/products",
            json!([{"id":7}]),
        ),
        (
            "categoryAttribute.get",
            "V1/categories/attributes/a%2Fb",
            json!({"id":7}),
        ),
        (
            "categoryAttribute.options",
            "V1/categories/attributes/a%2Fb/options",
            json!([{"id":7}]),
        ),
    ] {
        let mut mock = Mock::default().on("GET", path, 200, response);
        let out = run(
            op,
            json!({"id":7,"attributeCode":"a/b","rootCategoryId":"{root}","depth":3}),
            json!([{"root":7}]),
            &mut mock,
        )
        .unwrap();
        assert_eq!(out, vec![json!({"id":7})]);
        if op == "category.tree" {
            assert_eq!(
                mock.sent[0].url,
                format!("{BASE}{path}?rootCategoryId=7&depth=3")
            );
        }
        if op.ends_with(".list") {
            assert!(mock.sent[0].url.contains("searchCriteria"));
        }
    }
    let link = json!({"productLink":{"category_id":7,"sku":"A/B","position":4}});
    for (op, method, path, expected) in [
        (
            "category.create",
            "POST",
            "V1/categories",
            json!({"category":{"name":"Sale"}}),
        ),
        (
            "category.update",
            "PUT",
            "V1/categories/7",
            json!({"category":{"name":"Sale","id":7}}),
        ),
        ("category.delete", "DELETE", "V1/categories/7", Value::Null),
        (
            "category.move",
            "PUT",
            "V1/categories/7/move",
            json!({"parentId":2,"afterId":0}),
        ),
        (
            "category.assignProduct",
            "POST",
            "V1/categories/7/products",
            link.clone(),
        ),
        (
            "category.updateProduct",
            "PUT",
            "V1/categories/7/products",
            link,
        ),
        (
            "category.removeProduct",
            "DELETE",
            "V1/categories/7/products/A%2FB",
            Value::Null,
        ),
    ] {
        let mut mock = Mock::default().on(method, path, 200, json!(true));
        let out=run(op,json!({"id":7,"parentId":"2","afterId":0,"sku":"{sku}","position":4,"data":{"name":"Sale"}}),json!([{"sku":"A/B"}]),&mut mock).unwrap();
        assert_eq!(out[0]["result"], true);
        if expected.is_null() {
            assert!(mock.sent[0].body.is_none())
        } else {
            assert_eq!(body(&mock.sent[0]), expected)
        }
    }
}

#[test]
fn sales_reads() {
    for (op, path) in [
        ("orderItem.list", "V1/orders/items"),
        ("invoice.list", "V1/invoices"),
        ("creditMemo.list", "V1/creditmemos"),
        ("transaction.list", "V1/transactions"),
        ("shipment.list", "V1/shipments"),
        ("order.comments", "V1/orders/7/comments"),
        ("invoice.comments", "V1/invoices/7/comments"),
        ("shipment.comments", "V1/shipment/7/comments"),
        ("creditMemo.comments", "V1/creditmemo/7/comments"),
    ] {
        let mut mock = Mock::default().on("GET", path, 200, page(json!([{"entity_id":9}]), 1));
        let out = run(op, json!({"id":7,"orderId":4}), json!([]), &mut mock).unwrap();
        assert_eq!(out, vec![json!({"entity_id":9})]);
        assert_eq!(mock.sent[0].url.contains("order_id"), op.ends_with(".list"));
    }
    for (op, path) in [
        ("orderItem.get", "V1/orders/items/7"),
        ("invoice.get", "V1/invoices/7"),
        ("creditMemo.get", "V1/creditmemo/7"),
        ("transaction.get", "V1/transactions/7"),
    ] {
        let mut mock = Mock::default().on("GET", path, 200, json!({"id":7,"items":[]}));
        assert_eq!(
            run(op, json!({"id":7}), json!([]), &mut mock).unwrap(),
            vec![json!({"id":7,"items":[]})]
        );
    }
    let mut mock = Mock::default().on("GET", "V1/orders/7/statuses", 200, json!("ready"));
    assert_eq!(
        run("order.getStatus", json!({"id":7}), json!([]), &mut mock).unwrap(),
        vec![json!({"orderId":7,"status":"ready"})]
    );
}

#[test]
fn sales_writes() {
    let entity = json!({"entity":{"name":"Example"}});
    let comment = json!({"entity":{"parent_id":7,"comment":"OK","is_visible_on_front":0,"is_customer_notified":1}});
    for (op, method, path, expected) in [
        ("order.create", "PUT", "V1/orders/create", entity.clone()),
        ("order.save", "POST", "V1/orders", entity.clone()),
        (
            "order.updateAddress",
            "PUT",
            "V1/orders/7",
            json!({"entity":{"name":"Example","parent_id":7}}),
        ),
        ("invoice.save", "POST", "V1/invoices/", entity.clone()),
        ("shipment.save", "POST", "V1/shipment/", entity.clone()),
        ("creditMemo.save", "POST", "V1/creditmemo", entity),
        ("order.sendEmail", "POST", "V1/orders/7/emails", json!({})),
        (
            "invoice.sendEmail",
            "POST",
            "V1/invoices/7/emails",
            json!({}),
        ),
        (
            "creditMemo.sendEmail",
            "POST",
            "V1/creditmemo/7/emails",
            json!({}),
        ),
        (
            "invoice.capture",
            "POST",
            "V1/invoices/7/capture",
            json!({}),
        ),
        (
            "creditMemo.refund",
            "POST",
            "V1/creditmemo/refund",
            json!({"creditmemo":{"name":"Example"},"offlineRequested":true}),
        ),
        (
            "invoice.addComment",
            "POST",
            "V1/invoices/comments",
            comment.clone(),
        ),
        (
            "creditMemo.addComment",
            "POST",
            "V1/creditmemo/7/comments",
            comment,
        ),
        (
            "order.setStatus",
            "POST",
            "V1/orders/7/comments",
            json!({"statusHistory":{"status":"ready","comment":"OK","is_customer_notified":1,"is_visible_on_front":0}}),
        ),
        (
            "shipment.deleteTrack",
            "DELETE",
            "V1/shipment/track/7",
            Value::Null,
        ),
    ] {
        let mut mock = Mock::default().on(method, path, 200, json!(true));
        let out=run(op,json!({"id":7,"confirm":true,"data":{"name":"Example"},"comment":"OK","notify":true,"status":"ready"}),json!([]),&mut mock).unwrap();
        assert_eq!(out[0]["result"], true);
        if expected.is_null() {
            assert!(mock.sent[0].body.is_none())
        } else {
            assert_eq!(body(&mock.sent[0]), expected, "{op}")
        }
    }
}

#[test]
fn removed_operations_reject_saved_settings_before_http() {
    for op in [
        "invoice.void",
        "creditMemo.cancel",
        "website.update",
        "website.delete",
        "storeGroup.update",
        "storeGroup.delete",
        "storeView.update",
        "storeView.delete",
    ] {
        let mut mock = Mock::default();
        let resource = op.split_once('.').unwrap().0;
        let result = run(
            op,
            json!({"resource":resource,"id":"7","confirm":true,"data":{"name":"Renamed"}}),
            json!([{}]),
            &mut mock,
        );
        assert!(
            matches!(result, Err(Error::Config(message)) if message.contains("unknown operation"))
        );
        assert!(mock.sent.is_empty(), "{op}");
    }
}

#[test]
fn partial_documents_and_financial_guards() {
    for items in [json!([]), json!([{}]), json!([{"order_item_id":3,"qty":0}])] {
        assert!(matches!(
            run(
                "invoice.refund",
                json!({"id":7,"confirm":true,"items":items}),
                json!([]),
                &mut Mock::default()
            ),
            Err(Error::Config(_))
        ));
    }
    for (op, path, result) in [
        (
            "invoice.create",
            "V1/order/7/invoice",
            json!({"orderId":7,"invoiceId":9}),
        ),
        (
            "invoice.refund",
            "V1/invoice/7/refund",
            json!({"invoiceId":7,"creditMemoId":9}),
        ),
        (
            "order.refund",
            "V1/order/7/refund",
            json!({"orderId":7,"creditMemoId":9}),
        ),
    ] {
        let mut mock = Mock::default().on("POST", path, 200, json!(9));
        let out=run(op,json!({"id":7,"confirm":true,"items":[{"order_item_id":3,"qty":"{qty}"}],"arguments":{"extension_attributes":{}}}),json!([{"qty":2}]),&mut mock).unwrap();
        assert_eq!(out, vec![result]);
        let mut expected = json!({"notify":false,"appendComment":false,"items":[{"order_item_id":3,"qty":2}],"arguments":{"extension_attributes":{}}});
        if op == "invoice.create" {
            expected["capture"] = json!(false)
        }
        if op == "invoice.refund" {
            expected["isOnline"] = json!(false)
        }
        assert_eq!(body(&mock.sent[0]), expected);
    }
    for op in [
        "order.refund",
        "invoice.refund",
        "invoice.capture",
        "creditMemo.refund",
        "order.setStatus",
    ] {
        assert!(matches!(
            run(op, json!({"id":1}), json!([]), &mut Mock::default()),
            Err(Error::Config(_))
        ));
    }
    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/invoices",
            200,
            page(json!([{"entity_id":7,"increment_id":"0001"}]), 1),
        )
        .on("POST", "V1/invoices/7/capture", 200, json!(true));
    let config = json!({"id":"0001","idType":"increment","confirm":true});
    assert_eq!(
        run("invoice.capture", config.clone(), json!([]), &mut mock).unwrap()[0]["invoiceId"],
        7
    );
    assert!(mock.sent[0].url.contains("0001"));
    let mut mock = Mock::default().on(
        "GET",
        "V1/invoices",
        200,
        page(json!([{"entity_id":7,"increment_id":"0001"}]), 2),
    );
    assert!(matches!(
        run("invoice.capture", config, json!([]), &mut mock),
        Err(Error::Execution(_))
    ));
}

#[test]
fn store_context_and_directory() {
    let websites = json!([{"id":0,"code":"admin"},{"id":1,"code":"main"}]);
    let groups = json!([{"id":"2","website_id":"1","default_store_id":3,"root_category_id":8,"code":"shop"}]);
    let views = json!([{"id":3,"code":"de","store_group_id":2,"website_id":1,"is_active":1},{"id":4,"store_group_id":2,"website_id":1,"is_active":"0"}]);
    let configs = json!([{"id":"3","locale":"de_DE","default_display_currency_code":"EUR"}]);
    let hierarchy = || {
        Mock::default()
            .on("GET", "V1/store/websites", 200, websites.clone())
            .on("GET", "V1/store/storeGroups", 200, groups.clone())
            .on("GET", "V1/store/storeViews", 200, views.clone())
            .on("GET", "V1/store/storeConfigs", 200, configs.clone())
    };
    let out = run(
        "store.hierarchy",
        json!({"includeConfig":true}),
        json!([]),
        &mut hierarchy(),
    )
    .unwrap();
    let sites = out[0]["websites"].as_array().unwrap();
    assert_eq!(sites.len(), 1);
    let assigned = sites[0]["store_groups"][0]["store_views"]
        .as_array()
        .unwrap();
    assert_eq!(assigned.len(), 1);
    assert_eq!(assigned[0]["config"], configs[0]);
    let out = run(
        "store.resolve",
        json!({"code":"de"}),
        json!([]),
        &mut hierarchy(),
    )
    .unwrap();
    assert_eq!(out[0]["website_code"], "main");
    assert_eq!(out[0]["root_category_id"], 8);
    assert_eq!(out[0]["currency"], "EUR");
    let flat = run(
        "store.hierarchy",
        json!({"layout":"view","includeInactive":true,"includeConfig":true}),
        json!([]),
        &mut hierarchy(),
    )
    .unwrap();
    assert_eq!(flat.len(), 2);
    assert_eq!(flat[0], out[0]);
    let mut mock = Mock::default()
        .on("GET", "V1/store/storeGroups", 200, groups.clone())
        .on("GET", "V1/categories/8", 200, json!({"id":8}));
    assert_eq!(
        run(
            "storeGroup.rootCategory",
            json!({"id":2}),
            json!([]),
            &mut mock
        )
        .unwrap()[0]["id"],
        8
    );
    let mut mock = Mock::default()
        .on("GET", "V1/store/storeGroups", 200, groups.clone())
        .on("GET", "V1/store/storeViews", 200, views.clone());
    assert_eq!(
        run(
            "storeGroup.defaultStoreView",
            json!({"id":2}),
            json!([]),
            &mut mock
        )
        .unwrap()[0],
        views[0]
    );
    let country = json!({"id":"DE","available_regions":[{"id":"BE"}]});
    for (op, path, response, settings, expected) in [
        (
            "website.getByCode",
            "V1/store/websites",
            websites.clone(),
            json!({"code":"main"}),
            json!([websites[1]]),
        ),
        (
            "storeGroup.getByCode",
            "V1/store/storeGroups",
            groups.clone(),
            json!({"code":"shop"}),
            groups.clone(),
        ),
        (
            "storeView.getByCode",
            "V1/store/storeViews",
            views.clone(),
            json!({"code":"de"}),
            json!([views[0]]),
        ),
        (
            "website.storeGroups",
            "V1/store/storeGroups",
            groups.clone(),
            json!({"id":1}),
            groups,
        ),
        (
            "website.storeViews",
            "V1/store/storeViews",
            views.clone(),
            json!({"id":1}),
            views.clone(),
        ),
        (
            "storeGroup.storeViews",
            "V1/store/storeViews",
            views.clone(),
            json!({"id":2}),
            views.clone(),
        ),
        (
            "storeView.active",
            "V1/store/storeViews",
            views.clone(),
            json!({}),
            json!([views[0]]),
        ),
        (
            "storeView.config",
            "V1/store/storeConfigs",
            configs.clone(),
            json!({"id":3}),
            configs,
        ),
        (
            "country.list",
            "V1/directory/countries",
            json!([country]),
            json!({}),
            json!([country]),
        ),
        (
            "country.get",
            "V1/directory/countries/DE",
            country.clone(),
            json!({"code":"DE"}),
            json!([country]),
        ),
        (
            "region.list",
            "V1/directory/countries/DE",
            country,
            json!({"code":"DE"}),
            json!([{"id":"BE"}]),
        ),
        (
            "currency.info",
            "V1/directory/currency",
            json!({"base_currency_code":"USD"}),
            json!({}),
            json!([{"base_currency_code":"USD"}]),
        ),
        (
            "customerGroup.get",
            "V1/customerGroups/4",
            json!({"id":4}),
            json!({"id":4}),
            json!([{"id":4}]),
        ),
    ] {
        let mut mock = Mock::default().on("GET", path, 200, response);
        assert_eq!(
            json!(run(op, settings, json!([]), &mut mock).unwrap()),
            expected,
            "{op}"
        );
    }
}

#[test]
fn scoped_requests() {
    let mut mock = Mock::default()
        .on("GET", "de/V1/categories/1", 200, json!({"name":"DE"}))
        .on("GET", "fr/V1/categories/1", 200, json!({"name":"FR"}));
    let out = run(
        "category.get",
        json!({"id":1,"scopeCode":"{code}"}),
        json!([{"code":"de"},{"code":"fr"}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out, vec![json!({"name":"DE"}), json!({"name":"FR"})]);
    assert!(matches!(
        run(
            "category.get",
            json!({"id":1,"scopeCode":"../bad"}),
            json!([]),
            &mut Mock::default()
        ),
        Err(Error::Config(_))
    ));
}

#[test]
fn reference_data() {
    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/store/websites",
            200,
            json!([{"id":1,"default_group_id":2}]),
        )
        .on(
            "GET",
            "V1/store/storeGroups",
            200,
            json!([{"id":2,"name":"Shop"}]),
        );
    assert_eq!(
        run(
            "website.defaultStoreGroup",
            json!({"id":1}),
            json!([]),
            &mut mock
        )
        .unwrap()[0]["name"],
        "Shop"
    );
    for (op, key, value) in [
        ("locale.list", "locale", "de_DE"),
        ("timezone.list", "timezone", "Europe/Berlin"),
    ] {
        let mut mock = Mock::default().on(
            "GET",
            "V1/store/storeConfigs",
            200,
            json!([{key:value},{key:value}]),
        );
        assert_eq!(
            run(op, json!({}), json!([]), &mut mock).unwrap(),
            vec![json!({key:value})]
        );
    }
    let states = run(
        "orderState.list",
        json!({}),
        json!([]),
        &mut Mock::default(),
    )
    .unwrap();
    assert!(states.contains(&json!({"state":"processing"})));
    let status = json!({"state":"processing","status":"ready"});
    let mut mock = Mock::default().on("GET", "V1/orders", 200, page(json!([status, status]), 2));
    assert_eq!(
        run(
            "orderStatus.list",
            json!({"outputMode":"raw"}),
            json!([]),
            &mut mock
        )
        .unwrap(),
        vec![json!({"items":[status]})]
    );
    assert!(
        query(&mock.sent[0]).contains(&("fields".into(), "items[state,status],total_count".into()))
    );
    let mut mock=Mock::default().on("GET","V1/orders/7/comments",200,page(json!([
        {"created_at":"2026-01-01","status":"pending"},{"created_at":"2026-02-01","status":"ready"}
    ]),2));
    assert_eq!(
        run(
            "order.statusHistory",
            json!({"id":7,"since":"2026-02-01"}),
            json!([]),
            &mut mock
        )
        .unwrap(),
        vec![json!({"order_id":7,"created_at":"2026-02-01","status":"ready"})]
    );
}

#[test]
fn every_operation_is_exercised() {
    // Keeps this suite honest when operations are added.
    let source = include_str!("operations.rs");
    for op in OPERATIONS {
        assert!(
            source.contains(&format!("\"{}\"", op.value)),
            "no test for {}",
            op.value
        );
    }
}

#[test]
fn rest_request_with_filters_query_and_body() {
    let mut mock = Mock::default().on("POST", "V1/products/MH01/media", 200, json!(12));
    let out = run(
        "rest.request",
        json!({"method": "POST", "path": "/V1/products/{sku}/media", "data": "{\"entry\": {\"label\": \"{label}\", \"position\": \"{pos}\"}}", "queryParams": [{"name": "storeId", "value": "{store}"}]}),
        json!([{"sku": "MH01", "label": "Front", "pos": 2, "store": 1}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out, vec![json!({"value": 12})]);
    let sent = &mock.sent[0];
    assert_eq!(
        body(sent),
        json!({"entry": {"label": "Front", "position": 2}})
    );
    assert_eq!(query(sent), vec![("storeId".to_owned(), "1".to_owned())]);

    let mut mock = Mock::default().on(
        "GET",
        "V1/orders",
        200,
        page(json!([{"entity_id": 1}, {"entity_id": 2}]), 2),
    );
    let out = run(
        "rest.request",
        json!({"method": "GET", "path": "V1/orders", "filters": "status=pending", "sort": "created_at:desc", "pageSize": 5}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![page(json!([{"entity_id": 1}, {"entity_id": 2}]), 2)]
    );
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[pageSize]"),
        Some("5")
    );
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[filter_groups][0][filters][0][value]"
        ),
        Some("pending")
    );
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[sortOrders][0][direction]"
        ),
        Some("DESC")
    );
    assert!(mock.sent[0].body.is_none());

    let mut mock = Mock::default();
    let error = run(
        "rest.request",
        json!({"path": "https://evil.test/x"}),
        json!([]),
        &mut mock,
    )
    .unwrap_err();
    assert!(matches!(error, Error::Config(_)));
}

#[test]
fn rest_direct_data() {
    let object = json!({"id":7,"body":"note","headers":[],"status":"open"});
    let search = json!({"items":[1,2],"total_count":8,"next":"p"});
    for (response, expected) in [
        (object.clone(), json!([object])),
        (search.clone(), json!([search])),
        (
            json!([{"id":1},2,null,[3],2]),
            json!([{"id":1},{"value":2},{"value":null},{"value":[3]},{"value":2}]),
        ),
        (json!([]), json!([])),
        (json!(null), json!([{}])),
        (json!(false), json!([{"value":false}])),
        (json!("ok"), json!([{"value":"ok"}])),
        (json!(""), json!([{"value":""}])),
    ] {
        for method in ["GET", "POST"] {
            let mut mock = Mock::default().on(method, "V1/custom", 200, response.clone());
            let out = run(
                "rest.request",
                json!({"method":method,"path":"V1/custom","data":{"n":"{n}"}}),
                json!([{"n":42}]),
                &mut mock,
            )
            .unwrap();
            assert_eq!(Value::Array(out), expected);
            assert_eq!(mock.sent.len(), 1);
            if method == "POST" {
                assert_eq!(body(&mock.sent[0]), json!({"n":42}));
            } else {
                assert!(mock.sent[0].body.is_none());
            }
        }
    }
}

#[test]
fn rest_modes_and_named_searches() {
    let search = page(json!([{"id":1},{"id":2}]), 10);
    for (mode, reply, expected) in [
        ("split", search.clone(), json!([{"id":1},{"id":2}])),
        (
            "split",
            json!([false, null]),
            json!([{"value":false},{"value":null}]),
        ),
        ("split", json!(false), json!([{"result":false}])),
        ("raw", search.clone(), json!([search])),
        ("raw", json!([1, 2]), json!([{"items":[1,2]}])),
        ("raw", json!([]), json!([{"items":[]}])),
        ("raw", json!(null), json!([{"result":null}])),
        ("raw", json!(12), json!([{"result":12}])),
    ] {
        for key in ["outputMode", "restOutputMode"] {
            let mut mock = Mock::default().on("GET", "V1/orders", 200, reply.clone());
            let out = run(
                "rest.request",
                json!({"path":"V1/orders",key:mode}),
                json!([]),
                &mut mock,
            )
            .unwrap();
            assert_eq!(Value::Array(out), expected);
        }
    }
    // The editor initializes even hidden fields when a node is placed.
    let defaults = json!({"path":"V1/orders","restOutputMode":"direct","outputMode":"split"});
    let mut mock = Mock::default().on("GET", "V1/orders", 200, search.clone());
    assert_eq!(
        run("rest.request", defaults.clone(), json!([]), &mut mock).unwrap(),
        vec![search.clone()]
    );
    let mut mock = Mock::default().on("GET", "V1/orders", 200, search);
    assert_eq!(
        run("order.list", defaults, json!([]), &mut mock).unwrap(),
        vec![json!({"id":1}), json!({"id":2})]
    );
}

#[test]
fn rest_preserves_input_order_and_stops_on_error() {
    let config = json!({"method":"POST","path":"V1/{id}","data":{"id":"{id}"}});
    let mut mock = Mock::default()
        .on("POST", "V1/a", 200, json!([]))
        .on("POST", "V1/b", 200, json!([2, 1, 2]))
        .on("POST", "V1/c", 200, json!({"id":3}));
    let inputs = json!([{"id":"a"},{"id":"b"},{"id":"c"}]);
    let out = run("rest.request", config.clone(), inputs.clone(), &mut mock).unwrap();
    assert_eq!(
        Value::Array(out),
        json!([{"value":2},{"value":1},{"value":2},{"id":3}])
    );
    assert_eq!(mock.sent.len(), 3);
    for mode in ["direct", "split", "raw"] {
        let mut settings = config.clone();
        settings["restOutputMode"] = json!(mode);
        let mut mock = Mock::default().on("POST", "V1/a", 200, json!([1])).on(
            "POST",
            "V1/b",
            400,
            json!({"message":"Bad %1","parameters":["order"]}),
        );
        assert_eq!(
            run("rest.request", settings, inputs.clone(), &mut mock),
            Err(Error::Execution("Magento API error 400: Bad order".into()))
        );
        assert_eq!(mock.sent.len(), 2);
    }
}

#[test]
fn rest_item_budget_is_cumulative() {
    let config = json!({"path":"V1/test"});
    let mut mock = Mock::default().on("GET", "V1/test", 200, json!([1])).on(
        "GET",
        "V1/test",
        200,
        Value::Array(vec![Value::Null; 100_000]),
    );
    assert_eq!(
        run(
            "rest.request",
            config.clone(),
            json!([{}, {}, {}]),
            &mut mock
        ),
        Err(Error::Execution(
            "Custom REST output exceeds 100,000 items".into()
        ))
    );
    assert_eq!(mock.sent.len(), 2);
    let mut mock = Mock::default().on(
        "GET",
        "V1/test",
        200,
        Value::Array(vec![json!({}); 100_000]),
    );
    assert_eq!(
        run("rest.request", config, json!([]), &mut mock)
            .unwrap()
            .len(),
        100_000
    );
}

#[test]
fn rest_byte_budget_counts_wrappers_and_separators() {
    // Reserve room for each wrapper and comma, plus the extra bracket.
    let payload = 2 * 1024 * 1024 - r#"{"value":""},"#.len();
    for extra in [0, 1] {
        let mut mock = Mock::default();
        for i in 0..8 {
            let len = payload - usize::from(i == 0) + extra * usize::from(i == 7);
            mock = mock.on("POST", "V1/test", 200, json!(["x".repeat(len)]));
        }
        let result = run(
            "rest.request",
            json!({"method":"POST","path":"V1/test"}),
            Value::Array(vec![json!({}); 8]),
            &mut mock,
        );
        assert_eq!(mock.sent.len(), 8);
        if extra == 0 {
            assert_eq!(
                serde_json::to_vec(&result.unwrap()).unwrap().len(),
                16 * 1024 * 1024
            );
        } else {
            assert_eq!(
                result,
                Err(Error::Execution("Custom REST output exceeds 16 MiB".into()))
            );
        }
    }
}

#[test]
fn connection_test_and_modules() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/store/storeViews",
        200,
        json!([{"id": 0}, {"id": 1}]),
    );
    assert_eq!(
        run("connection.test", json!({}), json!([]), &mut mock).unwrap(),
        vec![json!({"ok": true, "storeViews": 2})]
    );
    let mut mock = Mock::default().on(
        "GET",
        "V1/modules",
        200,
        json!(["Magento_Store", "Magento_Catalog"]),
    );
    assert_eq!(
        run("module.list", json!({}), json!([]), &mut mock).unwrap(),
        vec![
            json!({"module": "Magento_Store"}),
            json!({"module": "Magento_Catalog"})
        ]
    );
    let mut mock = Mock::default().on("GET", "V1/modules", 200, json!(["A"]));
    assert_eq!(
        run(
            "module.list",
            json!({"outputMode": "raw"}),
            json!([]),
            &mut mock
        )
        .unwrap(),
        vec![json!({"items": ["A"]})]
    );
}

fn websites() -> Value {
    json!([
        {"id": 0, "code": "admin", "name": "Admin", "default_group_id": 0},
        {"id": 1, "code": "base", "name": "Main Website", "default_group_id": 1},
        {"id": 2, "code": "b2b", "name": "B2B Website", "default_group_id": 2}
    ])
}

#[test]
fn stores_websites_groups_views() {
    for (prefix, endpoint) in [
        ("website", "V1/store/websites"),
        ("storeGroup", "V1/store/storeGroups"),
        ("storeView", "V1/store/storeViews"),
    ] {
        let mut mock = Mock::default().on("GET", endpoint, 200, websites());
        let out = run(
            &format!("{prefix}.list"),
            json!({"filters": "id>0", "sort": "id:DESC"}),
            json!([]),
            &mut mock,
        )
        .unwrap();
        assert_eq!(
            out.iter()
                .map(|w| w["id"].as_i64().unwrap())
                .collect::<Vec<_>>(),
            vec![2, 1]
        );
        assert!(
            mock.sent[0].url.ends_with(endpoint),
            "local criteria are not sent"
        );

        let mut mock = Mock::default().on("GET", endpoint, 200, websites());
        let out = run(
            &format!("{prefix}.get"),
            json!({"id": "{website}"}),
            json!([{"website": 2}]),
            &mut mock,
        )
        .unwrap();
        assert_eq!(out[0]["code"], "b2b");

        let mut mock = Mock::default().on("GET", endpoint, 200, websites());
        let error = run(
            &format!("{prefix}.get"),
            json!({"id": "9"}),
            json!([]),
            &mut mock,
        )
        .unwrap_err();
        assert!(matches!(error, Error::Execution(ref m) if m.contains("9 not found")));

        let mut mock = Mock::default().on("GET", endpoint, 200, websites());
        let out = run(
            &format!("{prefix}.search"),
            json!({"query": "Website"}),
            json!([]),
            &mut mock,
        )
        .unwrap();
        assert_eq!(out.len(), 2);
    }
    // Explicit names for the coverage check:
    let _ = ["website.list", "website.get", "website.search"];
    let _ = ["storeGroup.list", "storeGroup.get", "storeGroup.search"];
    let _ = ["storeView.list", "storeView.get", "storeView.search"];

    let mut mock = Mock::default().on(
        "GET",
        "V1/store/storeConfigs",
        200,
        json!([{"id": 1, "code": "default", "locale": "en_US"}]),
    );
    assert_eq!(
        run("storeConfig.list", json!({}), json!([]), &mut mock).unwrap()[0]["locale"],
        "en_US"
    );
}

#[test]
fn customers() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/customers/search",
        200,
        page(json!([{"id": 1}]), 1),
    );
    run(
        "customer.list",
        json!({"filters": "email~*@example.com"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[filter_groups][0][filters][0][condition_type]"
        ),
        Some("like")
    );
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[filter_groups][0][filters][0][value]"
        ),
        Some("%@example.com")
    );
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[currentPage]"),
        Some("1")
    );
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[pageSize]"),
        Some("20")
    );

    let mut mock = Mock::default().on("GET", "V1/customers/search", 200, page(json!([]), 0));
    run(
        "customer.search",
        json!({"query": "jane"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[filter_groups][0][filters][0][field]"
        ),
        Some("email")
    );
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[filter_groups][0][filters][0][value]"
        ),
        Some("%jane%")
    );

    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/customers/5",
            200,
            json!({"id": 5, "email": "a@b.c"}),
        )
        .on(
            "GET",
            "V1/customers/6",
            200,
            json!({"id": 6, "email": "d@e.f"}),
        );
    let out = run(
        "customer.get",
        json!({"id": "{id}"}),
        json!([{"id": 5}, {"id": 6}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out.len(), 2, "runs once per input item");

    let mut mock = Mock::default().on("POST", "V1/customers", 200, json!({"id": 7}));
    run(
        "customer.create",
        json!({"data": "{\"email\": \"{mail}\", \"firstname\": \"Jane\", \"lastname\": \"Doe\", \"password\": \"Secret123!\"}"}),
        json!([{"mail": "jane@example.com"}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[0]),
        json!({"customer": {"email": "jane@example.com", "firstname": "Jane", "lastname": "Doe"}, "password": "Secret123!"})
    );

    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/customers/5",
            200,
            json!({"id": 5, "email": "a@b.c", "firstname": "A", "website_id": 1}),
        )
        .on(
            "PUT",
            "V1/customers/5",
            200,
            json!({"id": 5, "firstname": "B"}),
        );
    run(
        "customer.update",
        json!({"id": "5", "data": {"firstname": "B"}}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[1]),
        json!({"customer": {"id": 5, "email": "a@b.c", "firstname": "B", "website_id": 1}})
    );

    let mut mock = Mock::default().on("DELETE", "V1/customers/5", 200, json!(true));
    assert_eq!(
        run("customer.delete", json!({"id": "5"}), json!([]), &mut mock).unwrap(),
        vec![json!({"id": 5, "result": true})]
    );

    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/customers/5",
            200,
            json!({"id": 5, "email": "a@b.c", "website_id": 2}),
        )
        .on(
            "POST",
            "V1/customers/confirm",
            400,
            json!({"message": "Confirmation isn't needed."}),
        );
    let out = run("customer.confirm", json!({"id": "5"}), json!([]), &mut mock).unwrap();
    assert_eq!(out[0]["result"], false);
    assert_eq!(
        body(&mock.sent[1]),
        json!({"email": "a@b.c", "websiteId": 2})
    );

    let mut mock = Mock::default().on("POST", "V1/customers/confirm", 200, json!(true));
    let out = run(
        "customer.confirm",
        json!({"email": "x@y.z", "websiteId": "3", "redirectUrl": "https://shop.test/x"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out[0]["result"], true);
    assert_eq!(
        body(&mock.sent[0]),
        json!({"email": "x@y.z", "websiteId": 3, "redirectUrl": "https://shop.test/x"})
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/customerGroups/search",
        200,
        page(json!([{"id": 0, "code": "NOT LOGGED IN"}]), 1),
    );
    assert_eq!(
        run("customerGroup.list", json!({}), json!([]), &mut mock).unwrap()[0]["code"],
        "NOT LOGGED IN"
    );
}

#[test]
fn orders() {
    let mut mock = Mock::default().on("GET", "V1/orders", 200, page(json!([{"entity_id": 1}]), 1));
    run(
        "order.list",
        json!({"status": "pending", "customerEmail": "a@b.c", "storeId": "1", "dateFrom": "2026-01-01", "dateTo": "2026-02-01", "filters": "grand_total>10"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let q = query(&mock.sent[0]);
    let g = |i: usize, k: &str| {
        param(
            &mock.sent[0],
            &q,
            &format!("searchCriteria[filter_groups][{i}][filters][0][{k}]"),
        )
        .map(str::to_owned)
    };
    assert_eq!(g(0, "field").as_deref(), Some("grand_total"));
    assert_eq!(g(1, "field").as_deref(), Some("status"));
    assert_eq!(g(2, "field").as_deref(), Some("customer_email"));
    assert_eq!(g(3, "field").as_deref(), Some("store_id"));
    assert_eq!(g(4, "condition_type").as_deref(), Some("gteq"));
    assert_eq!(g(5, "condition_type").as_deref(), Some("lteq"));

    let mut mock = Mock::default().on("GET", "V1/orders", 200, page(json!([]), 0));
    run("order.latest", json!({"pageSize": 5}), json!([]), &mut mock).unwrap();
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[sortOrders][0][field]"),
        Some("created_at")
    );
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[pageSize]"),
        Some("5")
    );

    let mut mock = Mock::default().on("GET", "V1/orders", 200, page(json!([]), 0));
    run(
        "order.search",
        json!({"query": "0000001"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(
            &mock.sent[0],
            &q,
            "searchCriteria[filter_groups][0][filters][0][value]"
        ),
        Some("%0000001%")
    );

    // Get by increment ID falls back to a search and loads the full order.
    let mut mock = Mock::default()
        .on("GET", "V1/orders/000000042", 404, json!({"message": "The entity that was requested doesn't exist. Verify the entity and try again."}))
        .on("GET", "V1/orders", 200, page(json!([{"entity_id": 42, "increment_id": "000000042"}]), 1))
        .on("GET", "V1/orders/42", 200, json!({"entity_id": 42, "items": [{"sku": "A"}]}));
    let out = run(
        "order.get",
        json!({"id": "000000042"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![json!({"entity_id": 42, "items": [{"sku": "A"}]})],
        "order items are not split"
    );

    let mut mock = Mock::default()
        .on("GET", "V1/orders/X", 404, json!({"message": "nope"}))
        .on("GET", "V1/orders", 200, page(json!([]), 0));
    assert!(
        matches!(run("order.get", json!({"id": "X"}), json!([]), &mut mock), Err(Error::Execution(m)) if m.contains("not found"))
    );

    let mut mock = Mock::default().on("POST", "V1/orders/42/comments", 200, json!(true));
    run(
        "order.addComment",
        json!({"id": "42", "comment": "Shipped {n}", "status": "processing", "notify": true}),
        json!([{"n": 1}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[0]),
        json!({"statusHistory": {"comment": "Shipped 1", "is_customer_notified": 1, "is_visible_on_front": 0, "status": "processing"}})
    );

    for op in ["order.cancel", "order.hold", "order.unhold"] {
        let verb = op.trim_start_matches("order.");
        let mut mock =
            Mock::default().on("POST", &format!("V1/orders/42/{verb}"), 200, json!(true));
        assert_eq!(
            run(op, json!({"id": "42"}), json!([]), &mut mock).unwrap(),
            vec![json!({"orderId": 42, "result": true})]
        );
    }
}

#[test]
fn products_and_attributes() {
    let mut mock = Mock::default().on("GET", "V1/products", 200, page(json!([{"sku": "A"}]), 1));
    run(
        "product.list",
        json!({"fields": "items[sku],total_count"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[sortOrders][0][field]"),
        Some("entity_id")
    );
    assert_eq!(
        param(&mock.sent[0], &q, "fields"),
        Some("items[sku],total_count")
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/products/MH01%2FXS",
        200,
        json!({"sku": "MH01/XS"}),
    );
    assert_eq!(
        run(
            "product.get",
            json!({"sku": "{sku}"}),
            json!([{"sku": "MH01/XS"}]),
            &mut mock
        )
        .unwrap()[0]["sku"],
        "MH01/XS"
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/products/A/media",
        200,
        json!([{"id": 1, "file": "/a.jpg"}]),
    );
    assert_eq!(
        run("product.media", json!({"sku": "A"}), json!([]), &mut mock).unwrap()[0]["file"],
        "/a.jpg"
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/products/types",
        200,
        json!([{"name": "simple", "label": "Simple Product"}]),
    );
    assert_eq!(
        run("productType.list", json!({}), json!([]), &mut mock)
            .unwrap()
            .len(),
        1
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/products/attributes",
        200,
        page(json!([{"attribute_code": "color"}]), 1),
    );
    run("productAttribute.list", json!({}), json!([]), &mut mock).unwrap();
    let q = query(&mock.sent[0]);
    assert_eq!(
        param(&mock.sent[0], &q, "searchCriteria[sortOrders][0][field]"),
        Some("attribute_code")
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/products/attributes/color",
        200,
        json!({"attribute_code": "color", "options": [{"label": "Red"}]}),
    );
    let out = run(
        "productAttribute.get",
        json!({"attributeCode": "color"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out[0]["options"][0]["label"], "Red");

    let mut mock = Mock::default().on(
        "GET",
        "V1/products/attributes/types",
        200,
        json!([{"value": "text", "label": "Text Field"}]),
    );
    run("productAttributeType.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/products/links/types",
        200,
        json!([{"code": 1, "name": "related"}]),
    );
    run("productLinkType.list", json!({}), json!([]), &mut mock).unwrap();

    let mut mock = Mock::default().on(
        "GET",
        "V1/eav/attribute-sets/list",
        200,
        page(json!([{"attribute_set_id": 4}]), 1),
    );
    run("attributeSet.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/eav/attribute-sets/4",
        200,
        json!({"attribute_set_id": 4}),
    );
    run("attributeSet.get", json!({"id": "4"}), json!([]), &mut mock).unwrap();
}

#[test]
fn inventory_and_carts() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/inventory/stocks",
        200,
        page(json!([{"stock_id": 1}]), 1),
    );
    run("stock.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("GET", "V1/inventory/stocks/1", 200, json!({"stock_id": 1}));
    run("stock.get", json!({"id": "1"}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/inventory/stock-resolver/website/base",
        200,
        json!({"stock_id": 1}),
    );
    assert_eq!(
        run(
            "stock.resolve",
            json!({"salesChannelCode": "base"}),
            json!([]),
            &mut mock
        )
        .unwrap(),
        vec![json!({"stock_id": 1})]
    );
    let mut mock = Mock::default().on(
        "GET",
        "V1/inventory/sources",
        200,
        page(json!([{"source_code": "default"}]), 1),
    );
    run("source.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/inventory/source-selection-algorithm-list",
        200,
        json!([{"code": "priority"}]),
    );
    run(
        "sourceSelectionAlgorithm.list",
        json!({}),
        json!([]),
        &mut mock,
    )
    .unwrap();

    let mut mock = Mock::default().on("GET", "V1/carts/search", 200, page(json!([{"id": 3}]), 1));
    run("cart.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("GET", "V1/carts/3", 200, json!({"id": 3, "items": []}));
    assert_eq!(
        run("cart.get", json!({"id": "3"}), json!([]), &mut mock).unwrap()[0]["id"],
        3
    );
    let mut mock = Mock::default().on("GET", "V1/carts/3/totals", 200, json!({"grand_total": 10}));
    run("cart.totals", json!({"id": "3"}), json!([]), &mut mock).unwrap();
}

#[test]
fn ship_without_comment() {
    for mut config in [
        json!({}),
        json!({"comment": ""}),
        json!({"comment": " \n "}),
        json!({"comment": "{note}"}),
    ] {
        config["id"] = json!("42");
        config["shipItems"] = json!([{"order_item_id": 7, "qty": 1}]);
        config["notify"] = json!(true);
        config["visibleOnFront"] = json!(true);
        let mut mock = Mock::default().on("POST", "V1/order/42/ship", 200, json!(9));
        let result = run("shipment.create", config, json!([{"note": " "}]), &mut mock).unwrap();
        assert_eq!(result, vec![json!({"orderId":42,"shipmentId":9})]);
        assert_eq!(
            body(&mock.sent[0]),
            json!({"notify":true,"appendComment":false,"items":[{"order_item_id":7,"qty":1}]})
        );
    }
}

#[test]
fn shipments() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/shipments",
        200,
        page(json!([{"entity_id": 1}]), 1),
    );
    run("shipment.list", json!({}), json!([]), &mut mock).unwrap();

    let mut mock = Mock::default().on("GET", "V1/shipment/7", 200, json!({"entity_id": 7}));
    run("shipment.get", json!({"id": "7"}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default()
        .on("GET", "V1/shipment/000000001", 404, json!({"message": "x"}))
        .on(
            "GET",
            "V1/shipments",
            200,
            page(json!([{"entity_id": 1, "increment_id": "000000001"}]), 1),
        );
    assert_eq!(
        run(
            "shipment.get",
            json!({"id": "000000001"}),
            json!([]),
            &mut mock
        )
        .unwrap()[0]["entity_id"],
        1
    );

    let mut mock = Mock::default().on("POST", "V1/order/42/ship", 200, json!("9"));
    let out = run(
        "shipment.create",
        json!({"id": "{order}", "notify": true, "comment": "Packed", "visibleOnFront": true, "appendComment": true, "tracks": "[{\"carrier_code\": \"ups\", \"title\": \"UPS\", \"track_number\": \"{track}\"}]"}),
        json!([{"order": 42, "track": "1Z"}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out, vec![json!({"orderId": 42, "shipmentId": "9"})]);
    assert_eq!(
        body(&mock.sent[0]),
        json!({"notify": true, "appendComment": true, "comment": {"extension_attributes": {}, "comment": "Packed", "is_visible_on_front": 1}, "tracks": [{"carrier_code": "ups", "title": "UPS", "track_number": "1Z"}]})
    );
    let mut mock = Mock::default();
    assert!(matches!(
        run(
            "shipment.create",
            json!({"id": "1", "shipItems": "{\"a\":1}"}),
            json!([]),
            &mut mock
        ),
        Err(Error::Config(_))
    ));

    let mut mock = Mock::default().on("GET", "V1/shipment/7/label", 200, json!("JVBERi0="));
    assert_eq!(
        run("shipment.label", json!({"id": "7"}), json!([]), &mut mock).unwrap(),
        vec![json!({"shipmentId": 7, "label": "JVBERi0="})]
    );

    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/shipment/7",
            200,
            json!({"entity_id": 7, "order_id": 42}),
        )
        .on("POST", "V1/shipment/track", 200, json!({"entity_id": 3}));
    run(
        "shipment.addTrack",
        json!({"id": "7", "carrierCode": "dhl", "trackNumber": "123"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[1]),
        json!({"entity": {"order_id": 42, "parent_id": 7, "carrier_code": "dhl", "title": "dhl", "track_number": "123"}})
    );

    let mut mock = Mock::default().on("POST", "V1/shipment/7/emails", 200, json!(true));
    run(
        "shipment.sendEmail",
        json!({"id": "7"}),
        json!([]),
        &mut mock,
    )
    .unwrap();

    let mut mock = Mock::default().on(
        "POST",
        "V1/shipment/7/comments",
        200,
        json!({"entity_id": 11}),
    );
    let out = run(
        "shipment.addComment",
        json!({"id": "7", "comment": "Hi", "visibleOnFront": true}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out, vec![json!({"shipmentId": 7, "entity_id": 11})]);
    assert_eq!(body(&mock.sent[0])["entity"]["is_visible_on_front"], 1);
}

#[test]
fn tax_and_b2b() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/taxClasses/search",
        200,
        page(json!([{"class_id": 3}]), 1),
    );
    run("taxClass.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("GET", "V1/taxClasses/3", 200, json!({"class_id": 3}));
    run("taxClass.get", json!({"id": "3"}), json!([]), &mut mock).unwrap();

    let mut mock = Mock::default().on("GET", "V1/company", 200, page(json!([{"id": 1}]), 1));
    run("company.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("GET", "V1/company/1", 200, json!({"id": 1}));
    run("company.get", json!({"id": "1"}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("POST", "V1/company", 200, json!({"id": 2}));
    run(
        "company.create",
        json!({"data": {"company_name": "{name}"}}),
        json!([{"name": "ACME"}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[0]),
        json!({"company": {"company_name": "ACME"}})
    );
    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/company/2",
            200,
            json!({"id": 2, "company_name": "ACME", "status": 1}),
        )
        .on("PUT", "V1/company/2", 200, json!({"id": 2}));
    run(
        "company.update",
        json!({"id": "2", "data": "{\"company\": {\"status\": 2}}"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[1]),
        json!({"company": {"id": 2, "company_name": "ACME", "status": 2}})
    );
    let mut mock = Mock::default().on("DELETE", "V1/company/2", 200, json!(true));
    run("company.delete", json!({"id": "2"}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/company/role",
        200,
        page(json!([{"role_id": 1}]), 1),
    );
    run("companyRole.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("GET", "V1/company/role/1", 200, json!({"role_id": 1}));
    run("companyRole.get", json!({"id": "1"}), json!([]), &mut mock).unwrap();

    let mut mock = Mock::default().on(
        "GET",
        "V1/companyCredits/company/2",
        200,
        json!({"id": 5, "balance": 0}),
    );
    run(
        "companyCredit.get",
        json!({"id": "2"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let mut mock = Mock::default()
        .on("GET", "V1/companyCredits/company/2", 200, json!({"id": 5}))
        .on(
            "GET",
            "V1/companyCredits/history",
            200,
            page(json!([{"type": 1}]), 1),
        );
    run(
        "companyCredit.history",
        json!({"id": "2"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let q = query(&mock.sent[1]);
    assert_eq!(
        param(
            &mock.sent[1],
            &q,
            "searchCriteria[filter_groups][0][filters][0][field]"
        ),
        Some("company_credit_id")
    );
    assert_eq!(
        param(
            &mock.sent[1],
            &q,
            "searchCriteria[filter_groups][0][filters][0][value]"
        ),
        Some("5")
    );

    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/companyCredits/5",
            200,
            json!({"id": 5, "currency_code": "EUR"}),
        )
        .on(
            "POST",
            "V1/companyCredits/5/increaseBalance",
            200,
            json!(true),
        );
    let out = run(
        "companyCredit.increase",
        json!({"id": "5", "amount": "100.5", "comment": "Top up", "purchaseOrder": "PO-1"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![json!({"creditId": 5, "result": true, "amount": 100.5, "currency": "EUR"})]
    );
    assert_eq!(
        body(&mock.sent[1]),
        json!({"value": 100.5, "currency": "EUR", "operationType": 1, "options": {"purchase_order": "PO-1", "order_increment": "", "currency_display": "EUR", "currency_base": "EUR"}, "comment": "Top up"})
    );
    let mut mock = Mock::default().on(
        "POST",
        "V1/companyCredits/5/decreaseBalance",
        200,
        json!(true),
    );
    run(
        "companyCredit.decrease",
        json!({"id": "5", "amount": "10", "currency": "USD", "creditOperationType": "2"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(body(&mock.sent[0])["operationType"], 2);
    let mut mock = Mock::default();
    assert!(matches!(
        run(
            "companyCredit.decrease",
            json!({"id": "5", "amount": "-1"}),
            json!([]),
            &mut mock
        ),
        Err(Error::Config(_))
    ));

    let mut mock = Mock::default().on(
        "GET",
        "V1/purchase-order-carts/9/totals",
        200,
        json!({"grand_total": 1}),
    );
    run(
        "purchaseOrderCart.totals",
        json!({"id": "9"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let mut mock = Mock::default().on(
        "POST",
        "V1/purchase-order-carts/9/estimate-shipping-methods-by-address-id",
        200,
        json!([{"carrier_code": "flatrate"}]),
    );
    let out = run(
        "purchaseOrderCart.shippingMethods",
        json!({"id": "9", "addressId": "4"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out[0]["carrier_code"], "flatrate");
    assert_eq!(body(&mock.sent[0]), json!({"addressId": 4}));
    let mut mock = Mock::default().on(
        "GET",
        "V1/purchase-order-carts/9/payment-information",
        200,
        json!({"payment_methods": []}),
    );
    run(
        "purchaseOrderCart.paymentInfo",
        json!({"id": "9"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
}

#[test]
fn projected_empty_pages_are_not_records() {
    for page in [
        json!({"items":null,"total_count":0}),
        json!({"total_count":0}),
        json!({"items":null,"total_count":5}),
    ] {
        for all in [false, true] {
            for mode in ["split", "raw"] {
                let mut mock = Mock::default().on("GET", "V1/products", 200, page.clone());
                let out = run(
                    "product.list",
                    json!({"returnAll":all,"outputMode":mode}),
                    json!([]),
                    &mut mock,
                )
                .unwrap();
                if mode == "split" {
                    assert!(out.is_empty());
                } else if all {
                    assert_eq!(
                        out,
                        vec![json!({"items":[],"total_count":page["total_count"]})]
                    );
                } else {
                    assert_eq!(out, vec![page.clone()]);
                }
            }
        }
    }
}

#[test]
fn saas_csv_preserves_cells_and_uses_one_json_request() {
    let settings = json!({
        "credential":{"origin":"https://shop.test", "fields":{"platform":"saas","tenant_id":"rest"}},
        "csvData":"\u{feff}sku;name;note\r\n001;\"a;\"\"b\"\"\";\r\n002;two;\"line\nbreak\"",
        "fieldSeparator":";", "multiValueSeparator":",", "emptyValueConstant":"__EMPTY__VALUE__",
        "behavior":"replace", "allowedErrorCount": 0
    });
    for status in [200, 503] {
        let mut mock = Mock::default().on("POST", "V1/import/json", status, json!(["processed"]));
        let result = run("import.csv", settings.clone(), json!([]), &mut mock);
        assert_eq!(result.is_ok(), status == 200);
        assert_eq!(mock.sent.len(), 1);
        assert_eq!(
            body(&mock.sent[0]),
            json!({"source":{
                "entity":"catalog_product","behavior":"replace","allowed_error_count":0,
                "validation_strategy":"validation-stop-on-errors",
                "items":[{"sku":"001","name":"a;\"b\"","note":""},{"sku":"002","name":"two","note":"line\nbreak"}]
            }})
        );
    }
    for (field, invalid) in [
        ("csvData", "sku;sku\n1;2"),
        ("csvData", "sku;\n1;2"),
        ("csvData", "sku\n"),
        ("csvData", "sku;name\n1"),
        ("csvData", "sku\n1;2"),
        ("csvData", "sku\n\"unfinished"),
        ("csvData", "sku\n\"a\"b"),
        ("csvData", "sku\na\"b"),
        ("fieldSeparator", "::"),
        ("multiValueSeparator", "/"),
        ("imagesFileDir", "images"),
        ("emptyValueConstant", "NONE"),
    ] {
        let mut bad = settings.clone();
        bad[field] = json!(invalid);
        assert!(matches!(
            run("import.csv", bad, json!([]), &mut Mock::default()),
            Err(Error::Config(_))
        ));
    }
}

#[test]
fn provider_lookup_uses_adobe_ids_and_preserves_saved_reads() {
    let providers = json!([
        {"id": 7, "provider_id": "first"},
        {"provider_id": "7", "label": "SaaS"},
        {"id": 8, "provider_id": "last"}
    ]);
    for (id, index) in [("7", 1), ("8", 2), ("first", 0)] {
        let mut mock =
            Mock::default().on("GET", "V1/eventing/eventProvider", 200, providers.clone());
        let rows = run("eventProvider.get", json!({"id": id}), json!([]), &mut mock).unwrap();
        assert_eq!(rows, vec![providers[index].clone()]);
    }
}

#[test]
fn duplicate_hook_names_never_unsubscribe_an_arbitrary_batch() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/webhooks/list",
        200,
        json!([
            {"hook_name":"shared","batch_name":"first"},
            {"hook_name":"shared","batch_name":"second"}
        ]),
    );
    let result = run(
        "webhook.unsubscribe",
        json!({"hookName":"shared"}),
        json!([]),
        &mut mock,
    );
    assert!(matches!(result, Err(Error::Execution(m)) if m.contains("Multiple webhook")));
    assert_eq!(mock.sent.len(), 1);
}

#[test]
fn webhooks_and_events() {
    let hooks = json!([{"hook_name": "validate", "webhook_method": "observer.x", "webhook_type": "before"}]);
    let mut mock = Mock::default().on("GET", "V1/webhooks/list", 200, hooks.clone());
    run("webhook.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/webhooks/supportedList",
        200,
        json!([{"name": "observer.x"}]),
    );
    run("webhook.supportedList", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on("GET", "V1/webhooks/list", 200, hooks.clone());
    assert_eq!(
        run(
            "webhook.get",
            json!({"hookName": "validate"}),
            json!([]),
            &mut mock
        )
        .unwrap()
        .len(),
        1
    );
    let mut mock = Mock::default().on("POST", "V1/webhooks/subscribe", 200, Value::Null);
    run(
        "webhook.subscribe",
        json!({"data": {"hook_name": "x", "url": "https://hook.test"}}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[0]),
        json!({"webhook": {"hook_name": "x", "url": "https://hook.test"}})
    );
    let mut mock = Mock::default()
        .on("GET", "V1/webhooks/list", 200, hooks.clone())
        .on("POST", "V1/webhooks/unsubscribe", 200, json!(true));
    run(
        "webhook.unsubscribe",
        json!({"hookName": "validate"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(body(&mock.sent[1]), json!({"webhook": hooks[0]}));

    let mut mock = Mock::default().on(
        "GET",
        "V1/adobe_io_events/check_configuration",
        200,
        json!({"status": "ok"}),
    );
    run("event.checkConfiguration", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/adobe_io_events/check_configuration",
        404,
        json!({"message": "Request does not match any route."}),
    );
    assert!(
        matches!(run("event.checkConfiguration", json!({}), json!([]), &mut mock), Err(Error::Execution(m)) if m.contains("Adobe I/O Events"))
    );
    let mut mock = Mock::default().on(
        "GET",
        "V1/eventing/supportedList",
        200,
        json!(["observer.catalog_product_save_after"]),
    );
    assert_eq!(
        run("event.supportedList", json!({}), json!([]), &mut mock).unwrap(),
        vec![json!({"event": "observer.catalog_product_save_after"})]
    );
    let mut mock = Mock::default().on(
        "GET",
        "V1/eventing/eventProvider",
        200,
        json!([{"id": "p1", "label": "Main"}]),
    );
    run("eventProvider.list", json!({}), json!([]), &mut mock).unwrap();
    let mut mock = Mock::default().on(
        "GET",
        "V1/eventing/eventProvider",
        200,
        json!([{"id": "p1", "label": "Main"}]),
    );
    assert_eq!(
        run(
            "eventProvider.get",
            json!({"id": "p1"}),
            json!([]),
            &mut mock
        )
        .unwrap()[0]["label"],
        "Main"
    );
    let mut mock = Mock::default().on(
        "POST",
        "V1/eventing/eventProvider",
        200,
        json!({"id": "p2"}),
    );
    run(
        "eventProvider.create",
        json!({"data": {"provider_id": "p2", "workspace_configuration": {"project": {}}}}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        body(&mock.sent[0])["eventProvider"]["workspace_configuration"],
        "{\"project\":{}}"
    );
    let mut mock = Mock::default().on("DELETE", "V1/eventing/eventProvider/p2", 200, json!(true));
    run(
        "eventProvider.delete",
        json!({"id": "p2"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
}

#[test]
fn import_limit_counts_json_and_base64_overhead_before_sending() {
    let limit = guest::client::HTTP_BODY_LIMIT;
    for (op, endpoint) in [
        ("import.json", "V1/import/json"),
        ("import.csv", "V1/import/csv"),
    ] {
        let config = |size| {
            if op == "import.csv" {
                json!({"csvData":"x".repeat(size)})
            } else {
                json!({"importSource":"data","data":[{"sku":"x".repeat(size)}]})
            }
        };
        let mut sample = Mock::default().on("POST", endpoint, 200, json!([]));
        run(op, config(3), json!([]), &mut sample).unwrap();
        let encoded = sample.sent[0].body.as_ref().unwrap().len();
        let remaining = limit - encoded;
        // CSV is encoded in groups of three input bytes and four output bytes.
        let size = 3 + if op == "import.csv" {
            remaining / 4 * 3
        } else {
            remaining
        };
        let mut accepted = Mock::default().on("POST", endpoint, 200, json!([]));
        run(op, config(size), json!([]), &mut accepted).unwrap();
        let actual = accepted.sent[0].body.as_ref().unwrap().len();
        assert_eq!(
            actual,
            limit - if op == "import.csv" { remaining % 4 } else { 0 }
        );
        let mut denied = Mock::default();
        let error = run(op, config(size + 1), json!([]), &mut denied).unwrap_err();
        assert!(matches!(error, Error::Execution(m) if m.contains("maximum 2 MiB")));
        assert!(denied.sent.is_empty());
    }
}

#[test]
fn imports() {
    let mut mock = Mock::default().on("POST", "V1/import/json", 200, json!([]));
    let out = run(
        "import.json",
        json!({"entityType": "catalog_product", "behavior": "append"}),
        json!([{"sku": "A", "price": 1}, {"sku": "B", "price": 2}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out, vec![json!({"items": [], "rows": 2})]);
    assert_eq!(
        body(&mock.sent[0]),
        json!({"source": {"entity": "catalog_product", "behavior": "append", "validation_strategy": "validation-stop-on-errors", "allowed_error_count": 10, "items": [{"sku": "A", "price": 1}, {"sku": "B", "price": 2}]}})
    );

    let mut mock = Mock::default().on(
        "POST",
        "V1/import/json",
        404,
        json!({"message": "Request does not match any route."}),
    );
    let error = run(
        "import.json",
        json!({"importSource": "data", "data": "[{\"sku\": \"A\"}]"}),
        json!([]),
        &mut mock,
    )
    .unwrap_err();
    assert!(matches!(error, Error::Execution(m) if m.contains("Import API")));

    let mut mock = Mock::default().on(
        "POST",
        "V1/import/csv",
        200,
        json!(["Entities Processed: 1"]),
    );
    run(
        "import.csv",
        json!({"csvData": "sku,price\nA,1\n", "fieldSeparator": ";"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    let sent = body(&mock.sent[0]);
    assert_eq!(sent["source"]["csv_data"], "c2t1LHByaWNlCkEsMQo=");
    assert_eq!(sent["source"]["import_field_separator"], ";");
}

#[test]
fn pagination_return_all_and_raw_output() {
    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/products",
            200,
            page(json!([{"sku": "A"}, {"sku": "B"}]), 5),
        )
        .on(
            "GET",
            "V1/products",
            200,
            page(json!([{"sku": "C"}, {"sku": "D"}]), 5),
        )
        .on("GET", "V1/products", 200, page(json!([{"sku": "E"}]), 5));
    let out = run(
        "product.list",
        json!({"returnAll": true, "pageSize": 2}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out.len(), 5);
    let pages: Vec<String> = mock
        .sent
        .iter()
        .map(|r| {
            param(r, &query(r), "searchCriteria[currentPage]")
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(pages, ["1", "2", "3"]);

    // Magento repeats the last page beyond the end: total_count stops the loop.
    let mut mock = Mock::default()
        .on(
            "GET",
            "V1/products",
            200,
            page(json!([{"sku": "A"}, {"sku": "B"}]), 4),
        )
        .on(
            "GET",
            "V1/products",
            200,
            page(json!([{"sku": "C"}, {"sku": "D"}]), 4),
        );
    assert_eq!(
        run(
            "product.list",
            json!({"returnAll": true, "pageSize": 2}),
            json!([]),
            &mut mock
        )
        .unwrap()
        .len(),
        4
    );

    let mut mock = Mock::default().on(
        "GET",
        "V1/products",
        200,
        page(json!([{"sku": "A"}, {"sku": "B"}]), 10),
    );
    let out = run(
        "product.list",
        json!({"returnAll": true, "pageSize": 2, "limit": 2, "outputMode": "raw"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![json!({"items": [{"sku": "A"}, {"sku": "B"}], "total_count": 10})]
    );

    let mut mock = Mock::default().on("GET", "V1/products", 200, page(json!([{"sku": "A"}]), 1));
    let out = run(
        "product.list",
        json!({"outputMode": "raw"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(out[0]["total_count"], 1);
}

#[test]
fn execute_once_and_platforms() {
    let mut mock = Mock::default().on("GET", "V1/modules", 200, json!(["A"]));
    run(
        "module.list",
        json!({"executeOnce": true}),
        json!([{}, {}, {}]),
        &mut mock,
    )
    .unwrap();
    assert_eq!(mock.sent.len(), 1);

    let mut mock = Mock::default().on("GET", "default/V1/modules", 200, json!([]));
    run(
        "module.list",
        json!({"credential": {"origin": "https://shop.test", "fields": {"platform": "paas", "store_code": "default"}}}),
        json!([]),
        &mut mock,
    )
    .unwrap();

    struct Saas(Vec<String>);
    impl Transport for Saas {
        fn fetch(&mut self, request: Request) -> Result<Response, String> {
            self.0.push(request.url);
            Ok(Response {
                status: 200,
                body: b"[]".to_vec(),
            })
        }
    }
    let mut saas = Saas(vec![]);
    let cfg = config(
        "module.list",
        json!({"credential": {"origin": "https://na1.api.commerce.adobe.com",
            "fields": {"platform": "saas", "tenant_id": "T1", "store_code": "ignored"}}}),
    );
    ops::execute(&cfg, &[], &mut saas).unwrap();
    assert_eq!(saas.0, ["https://na1.api.commerce.adobe.com/T1/V1/modules"]);

    // The REST endpoint as shown in Cloud Manager (Wormation passes it as `url`).
    let mut saas = Saas(vec![]);
    let cfg = config(
        "module.list",
        json!({"credential": {"type": "saas", "origin": "https://na1-sandbox.api.commerce.adobe.com",
            "url": "https://na1-sandbox.api.commerce.adobe.com/AbCdEf0123456789XyZ", "fields": {"client_id": "cid"}}}),
    );
    ops::execute(&cfg, &[], &mut saas).unwrap();
    assert_eq!(
        saas.0,
        ["https://na1-sandbox.api.commerce.adobe.com/AbCdEf0123456789XyZ/V1/modules"]
    );

    // A shop in a subdirectory.
    let mut paas = Saas(vec![]);
    let cfg = config(
        "module.list",
        json!({"credential": {"type": "paas", "origin": "https://example.com", "url": "https://example.com/shop", "fields": {}}}),
    );
    ops::execute(&cfg, &[], &mut paas).unwrap();
    assert_eq!(paas.0, ["https://example.com/shop/rest/V1/modules"]);

    // OAuth 1.0a uses the same shop routes. The host adds the signature.
    struct Shop(Vec<Request>);
    impl Transport for Shop {
        fn fetch(&mut self, request: Request) -> Result<Response, String> {
            self.0.push(request);
            Ok(Response {
                status: 200,
                body: b"[]".to_vec(),
            })
        }
    }
    let mut shop = Shop(vec![]);
    let cfg = config(
        "module.list",
        json!({"credential": {"type": "oauth1", "origin": "https://example.com", "url": "https://example.com/shop",
            "fields": {"consumer_key": "key", "signature_method": "HMAC-SHA256", "store_code": "de"}}}),
    );
    ops::execute(&cfg, &[], &mut shop).unwrap();
    assert_eq!(shop.0[0].url, "https://example.com/shop/rest/de/V1/modules");
    assert!(
        shop.0[0]
            .headers
            .iter()
            .all(|(name, _)| !name.eq_ignore_ascii_case("authorization"))
    );

    // The Admin URL host is rejected with the matching REST endpoint host.
    let cfg = config(
        "module.list",
        json!({"credential": {"type": "saas", "origin": "https://na1-sandbox.admin.commerce.adobe.com",
            "fields": {"instance_id": "T2"}}}),
    );
    match ops::execute(&cfg, &[], &mut Saas(vec![])) {
        Err(Error::Config(message)) => {
            assert!(
                message.contains("https://na1-sandbox.api.commerce.adobe.com"),
                "{message}"
            )
        }
        other => panic!("{other:?}"),
    }

    // The OAuth connection type implies SaaS (Wormation passes the type ID).
    let mut saas = Saas(vec![]);
    let cfg = config(
        "module.list",
        json!({"credential": {"type": "saas", "origin": "https://na1.api.commerce.adobe.com",
            "fields": {"client_id": "cid", "instance_id": "T2"}}}),
    );
    ops::execute(&cfg, &[], &mut saas).unwrap();
    assert_eq!(saas.0, ["https://na1.api.commerce.adobe.com/T2/V1/modules"]);
}

#[test]
fn resource_and_operation_must_match_before_http() {
    let mut mock = Mock::default();
    for extra in [
        json!({"resource":"invoice"}),
        json!({"resource":"unknown"}),
        json!({"resource":null}),
        json!({"operation":null}),
        json!({"operation":""}),
        json!({"$expressions":{"resource":"{{ $json.kind }}"}}),
        json!({"$expressions":{"operation":"{{ $json.action }}"}}),
    ] {
        let mut cfg = config("order.cancel", json!({"id": 7}));
        cfg.extend(extra.as_object().unwrap().clone());
        assert!(matches!(
            ops::execute(&cfg, &[], &mut mock),
            Err(Error::Config(_))
        ));
    }
    let mut cfg = config("order.cancel", json!({"id": 7}));
    cfg.remove("operation");
    assert!(matches!(
        ops::execute(&cfg, &[], &mut mock),
        Err(Error::Config(_))
    ));
    assert!(mock.sent.is_empty());
}

#[test]
fn split_results_keep_the_original_input_index() {
    let mut mock = Mock::default().on("GET", "V1/a", 200, json!([])).on(
        "GET",
        "V1/b",
        200,
        json!([{"id":1},{"id":2}]),
    );
    let mut rows = Vec::new();
    ops::execute_with(
        &config(
            "rest.request",
            json!({"resource":"rest","path":"V1/{path}"}),
        ),
        &[json!({"path":"a"}), json!({"path":"b"})],
        &mut mock,
        |origin, row| rows.push((origin, row)),
    )
    .unwrap();
    assert_eq!(
        rows,
        [(Some(1), json!({"id":1})), (Some(1), json!({"id":2}))]
    );
}

#[test]
fn configuration_errors() {
    let mut mock = Mock::default();
    let cases = [
        (
            json!({"credential": null}),
            "select an Adobe Commerce connection",
        ),
        (
            json!({"credential": "7f3c9a1e-0000-4000-8000-000000000001"}),
            "select an Adobe Commerce connection",
        ),
        (
            json!({"credential": {"origin": "", "fields": {}}}),
            "select an Adobe Commerce connection",
        ),
        (
            json!({"credential": {"origin": "shop.test", "fields": {}}}),
            "Service URL must start",
        ),
        (
            json!({"credential": {"origin": "https://shop.test", "fields": {"platform": "cloud"}}}),
            "unsupported connection type or platform 'cloud'",
        ),
        (
            json!({"credential": {"type": "other", "origin": "https://shop.test", "fields": {}}}),
            "unsupported connection type",
        ),
        (
            json!({"credential": {"origin": "https://x.test", "fields": {"platform": "saas"}}}),
            "use the full REST endpoint",
        ),
        (
            json!({"credential": {"origin": "https://x.test", "fields": {"platform": "saas", "tenant_id": "../a"}}}),
            "instance ID may only contain",
        ),
        (json!({"operation": "order.explode"}), "unknown operation"),
        (
            json!({"operation": "order.get"}),
            "Order ID or increment ID is required",
        ),
        (
            json!({"operation": "product.list", "filters": "status"}),
            "invalid filter",
        ),
        (
            json!({"operation": "product.list", "sort": "name:up"}),
            "invalid sort direction",
        ),
        (
            json!({"operation": "product.list", "pageSize": 0}),
            "pageSize must be an integer",
        ),
        (
            json!({"operation": "product.list", "outputMode": "table"}),
            "outputMode must be one of",
        ),
        (
            json!({"operation":"product.list","outputMode":"direct"}),
            "outputMode must be one of: split, raw",
        ),
        (
            json!({"operation":"rest.request","method":"POST","path":"V1/x","outputMode":"table"}),
            "outputMode must be one of",
        ),
        (
            json!({"operation":"rest.request","method":"POST","path":"V1/x","restOutputMode":false}),
            "restOutputMode must be one of",
        ),
        (
            json!({"operation": "customer.create", "data": "{nope"}),
            "data must be valid JSON",
        ),
        (
            json!({"operation": "customer.create", "data": "[1]"}),
            "Data must be a JSON object",
        ),
        (
            json!({"operation": "rest.request", "path": "V1/x", "method": "TRACE"}),
            "method must be one of",
        ),
        (json!({"operation": "import.csv"}), "csvData is required"),
        (
            json!({"executeOnce": "yes"}),
            "executeOnce must be a boolean",
        ),
    ];
    for (extra, expected) in cases {
        let operation = extra["operation"].as_str().unwrap_or("product.list");
        let cfg = config(operation, extra.clone());
        match ops::execute(&cfg, &[], &mut mock) {
            Err(Error::Config(message)) => assert!(
                message.contains(expected),
                "{message} does not contain {expected}"
            ),
            other => panic!("{extra}: expected config error, got {other:?}"),
        }
    }

    let mut mock = Mock::default();
    match run(
        "product.get",
        json!({"sku": "{missing}"}),
        json!([{"sku": "A"}]),
        &mut mock,
    ) {
        Err(Error::Execution(message)) => assert!(message.contains("{missing}")),
        other => panic!("{other:?}"),
    }

    // Stale settings of other operations are ignored.
    let mut mock = Mock::default().on("GET", "V1/modules", 200, json!([]));
    run(
        "module.list",
        json!({"filters": "not a filter", "data": "{nope"}),
        json!([]),
        &mut mock,
    )
    .unwrap();
}

#[test]
fn api_errors_surface_magento_messages() {
    let mut mock = Mock::default().on(
        "GET",
        "V1/products/X",
        404,
        json!({"message": "The product that was requested doesn't exist. Verify the product and try again."}),
    );
    match run("product.get", json!({"sku": "X"}), json!([]), &mut mock) {
        Err(Error::Execution(message)) => assert_eq!(
            message,
            "Magento API error 404: The product that was requested doesn't exist. Verify the product and try again. (GET https://shop.test/rest/V1/products/X)"
        ),
        other => panic!("{other:?}"),
    }
    struct Down;
    impl Transport for Down {
        fn fetch(&mut self, _: Request) -> Result<Response, String> {
            Err("plugin HTTP target is not allowed".into())
        }
    }
    let error = ops::execute(&config("module.list", json!({})), &[], &mut Down).unwrap_err();
    assert_eq!(
        error,
        Error::Execution("Magento API request failed: plugin HTTP target is not allowed".into())
    );
}
