//! Operation catalog and execution, ported from mage-remote-run's commands.

use serde_json::{Map, Value, json};

use crate::client::{ApiError, Client, Platform, Transport, encode_component};
use crate::search::{self, Criteria};
use crate::template::Scope;

mod categories;
mod sales;
mod stores;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The node settings are invalid; fixing the configuration is required.
    Config(String),
    /// The operation failed for the current data or remote state.
    Execution(String),
}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        Error::Execution(error.to_string())
    }
}

type Result<T> = std::result::Result<T, Error>;

/// Settings shared by all list operations.
pub const LIST: &[&str] = &[
    "filters",
    "sort",
    "returnAll",
    "limit",
    "page",
    "pageSize",
    "fields",
    "outputMode",
];
const SIMPLE_LIST: &[&str] = &["outputMode"];
const COMMENT: &[&str] = &["id", "comment", "notify", "visibleOnFront"];
const DOCUMENT: &[&str] = &[
    "id",
    "items",
    "notify",
    "appendComment",
    "comment",
    "visibleOnFront",
    "arguments",
];
const NONE: &[&str] = &[];

pub struct Operation {
    pub value: &'static str,
    pub label: &'static str,
    pub params: &'static [&'static str],
    /// Additional settings (beyond `params`).
    pub extra: &'static [&'static str],
}

impl Operation {
    /// Keep related Magento endpoints together in the resource picker.
    pub fn resource(&self) -> &'static str {
        let (prefix, _) = self.value.split_once('.').expect("namespaced operation");
        match prefix {
            "module" => "connection",
            "storeConfig" | "locale" | "timezone" => "store",
            "country" | "region" | "currency" => "directory",
            "categoryAttribute" => "category",
            "customerGroup" => "customer",
            "orderStatus" | "orderState" | "orderItem" => "order",
            "productType" | "productLinkType" => "product",
            "productAttribute" | "productAttributeType" | "attributeSet" => "attribute",
            "stock" | "source" | "sourceSelectionAlgorithm" => "inventory",
            "companyRole" | "companyCredit" => "company",
            "eventProvider" => "event",
            _ => prefix,
        }
    }

    pub fn uses(&self, name: &str) -> bool {
        match name {
            "idType" => self.document().is_some(),
            "scopeCode" => true,
            _ => self.params.contains(&name) || self.extra.contains(&name),
        }
    }

    fn document(&self) -> Option<&'static str> {
        if !self.params.contains(&"id") {
            return None;
        }
        match self.value {
            "invoice.create" | "shipment.create" => Some("orders"),
            "shipment.deleteTrack" => None,
            id if id.starts_with("order.") => Some("orders"),
            id if id.starts_with("invoice.") => Some("invoices"),
            id if id.starts_with("creditMemo.") => Some("creditmemos"),
            id if id.starts_with("shipment.") => Some("shipments"),
            _ => None,
        }
    }
}

macro_rules! op {
    ($value:literal, $label:literal, $params:expr) => {
        Operation {
            value: $value,
            label: $label,
            params: $params,
            extra: NONE,
        }
    };
    ($value:literal, $label:literal, $params:expr, $extra:expr) => {
        Operation {
            value: $value,
            label: $label,
            params: $params,
            extra: $extra,
        }
    };
}

pub const DEFAULT_RESOURCE: &str = "product";
pub const DEFAULT_OPERATION: &str = "product.list";

pub const OPERATIONS: &[Operation] = &[
    op!(
        "rest.request",
        "REST: Custom request",
        &[
            "method",
            "path",
            "queryParams",
            "data",
            "filters",
            "sort",
            "page",
            "pageSize",
            "restOutputMode",
            // Read pre-2.0 configurations that only have the list selector.
            "outputMode"
        ]
    ),
    op!("connection.test", "Connection: Test", NONE),
    op!("module.list", "List modules", SIMPLE_LIST),
    op!("website.list", "Websites: List", LIST),
    op!("website.get", "Websites: Get", &["id"]),
    op!(
        "website.search",
        "Websites: Search by code or name",
        &["query", "outputMode"]
    ),
    op!("website.update", "Websites: Update", &["id", "data"]),
    op!("website.delete", "Websites: Delete", &["id"]),
    op!("storeGroup.list", "Store groups: List", LIST),
    op!("storeGroup.get", "Store groups: Get", &["id"]),
    op!(
        "storeGroup.search",
        "Store groups: Search by code or name",
        &["query", "outputMode"]
    ),
    op!("storeGroup.update", "Store groups: Update", &["id", "data"]),
    op!("storeGroup.delete", "Store groups: Delete", &["id"]),
    op!("storeView.list", "Store views: List", LIST),
    op!("storeView.get", "Store views: Get", &["id"]),
    op!(
        "storeView.search",
        "Store views: Search by code or name",
        &["query", "outputMode"]
    ),
    op!("storeView.update", "Store views: Update", &["id", "data"]),
    op!("storeView.delete", "Store views: Delete", &["id"]),
    op!("storeConfig.list", "List configurations", SIMPLE_LIST),
    op!(
        "store.hierarchy",
        "Stores: Hierarchy",
        &["includeConfig", "includeInactive", "includeAdmin", "layout"]
    ),
    op!("store.resolve", "Stores: Resolve view context", &["code"]),
    op!("website.getByCode", "Websites: Get by code", &["code"]),
    op!(
        "storeGroup.getByCode",
        "Stores (groups): Get by code",
        &["code"]
    ),
    op!("storeView.getByCode", "Store views: Get by code", &["code"]),
    op!(
        "website.storeGroups",
        "Websites: List stores (groups)",
        &["id", "outputMode"]
    ),
    op!(
        "website.defaultStoreGroup",
        "Websites: Default store group",
        &["id"]
    ),
    op!("locale.list", "List locales in use", SIMPLE_LIST),
    op!("timezone.list", "List time zones in use", SIMPLE_LIST),
    op!(
        "website.storeViews",
        "Websites: List views",
        &["id", "outputMode"]
    ),
    op!(
        "storeGroup.storeViews",
        "Stores (groups): List views",
        &["id", "outputMode"]
    ),
    op!(
        "storeGroup.defaultStoreView",
        "Stores (groups): Default view",
        &["id"]
    ),
    op!(
        "storeGroup.rootCategory",
        "Stores (groups): Root category",
        &["id"]
    ),
    op!("storeView.active", "Store views: Active", SIMPLE_LIST),
    op!(
        "storeView.config",
        "Store views: Configuration by ID",
        &["id"]
    ),
    op!("country.list", "List countries", SIMPLE_LIST),
    op!("country.get", "Get country by code", &["code"]),
    op!(
        "region.list",
        "List regions by country",
        &["code", "outputMode"]
    ),
    op!("currency.info", "Get currency rates and symbols", NONE),
    op!(
        "category.tree",
        "Categories: Tree",
        &["rootCategoryId", "depth"]
    ),
    op!("category.list", "Categories: List", LIST),
    op!("category.get", "Categories: Get", &["id"]),
    op!("category.create", "Categories: Create", &["data"]),
    op!("category.update", "Categories: Update", &["id", "data"]),
    op!("category.delete", "Categories: Delete", &["id"]),
    op!(
        "category.move",
        "Categories: Move",
        &["id", "parentId", "afterId"]
    ),
    op!(
        "category.products",
        "Categories: List products",
        &["id", "outputMode"]
    ),
    op!(
        "category.assignProduct",
        "Categories: Assign product",
        &["id", "sku", "position"]
    ),
    op!(
        "category.updateProduct",
        "Categories: Update product position",
        &["id", "sku", "position"]
    ),
    op!(
        "category.removeProduct",
        "Categories: Remove product",
        &["id", "sku"]
    ),
    op!("categoryAttribute.list", "List attributes", LIST),
    op!("categoryAttribute.get", "Get attribute", &["attributeCode"]),
    op!(
        "categoryAttribute.options",
        "List attribute options",
        &["attributeCode", "outputMode"]
    ),
    op!("customer.list", "Customers: List", LIST),
    op!(
        "customer.search",
        "Customers: Search by email",
        &[
            "query",
            "returnAll",
            "limit",
            "page",
            "pageSize",
            "outputMode"
        ]
    ),
    op!("customer.get", "Customers: Get", &["id"]),
    op!("customer.create", "Customers: Create", &["data"]),
    op!("customer.update", "Customers: Update", &["id", "data"]),
    op!("customer.delete", "Customers: Delete", &["id"]),
    op!(
        "customer.confirm",
        "Customers: Resend confirmation email",
        &["id", "email", "websiteId", "redirectUrl"]
    ),
    op!("customerGroup.list", "List groups", LIST),
    op!("customerGroup.get", "Get group", &["id"]),
    op!(
        "order.list",
        "Orders: List",
        LIST,
        &[
            "status",
            "state",
            "since",
            "customerEmail",
            "storeId",
            "dateFrom",
            "dateTo"
        ]
    ),
    op!(
        "order.latest",
        "Orders: Latest",
        &["page", "pageSize", "outputMode"]
    ),
    op!(
        "order.search",
        "Orders: Search by increment ID",
        &[
            "query",
            "returnAll",
            "limit",
            "page",
            "pageSize",
            "outputMode"
        ]
    ),
    op!("order.get", "Orders: Get by ID or increment ID", &["id"]),
    op!(
        "order.addComment",
        "Orders: Add comment / change status",
        &["id", "comment", "status", "notify", "visibleOnFront"]
    ),
    op!("order.cancel", "Orders: Cancel", &["id"]),
    op!("order.hold", "Orders: Hold", &["id"]),
    op!("order.unhold", "Orders: Unhold", &["id"]),
    op!("order.create", "Orders: Create (repository)", &["data"]),
    op!("order.save", "Orders: Save entity", &["data"]),
    op!(
        "order.updateAddress",
        "Orders: Save address",
        &["id", "data"]
    ),
    op!("order.sendEmail", "Orders: Send email", &["id"]),
    op!("order.getStatus", "Orders: Get status", &["id"]),
    op!(
        "order.setStatus",
        "Orders: Set status",
        &["id", "status", "comment", "notify", "visibleOnFront"]
    ),
    op!(
        "order.comments",
        "Orders: Status history and comments",
        &["id", "outputMode"]
    ),
    op!(
        "order.statusHistory",
        "Orders: Status history since",
        &["id", "since", "outputMode"]
    ),
    op!(
        "orderStatus.list",
        "List observed statuses",
        &[
            "filters",
            "sort",
            "page",
            "pageSize",
            "returnAll",
            "limit",
            "outputMode"
        ]
    ),
    op!("orderState.list", "List core states", SIMPLE_LIST),
    op!("orderItem.list", "List items", LIST, &["orderId"]),
    op!("orderItem.get", "Get item", &["id"]),
    op!(
        "invoice.list",
        "Invoices: List",
        LIST,
        &["orderId", "since"]
    ),
    op!("invoice.get", "Invoices: Get", &["id"]),
    op!(
        "invoice.create",
        "Invoices: Create for order",
        DOCUMENT,
        &["capture"]
    ),
    op!("invoice.save", "Invoices: Save entity", &["data"]),
    op!(
        "invoice.capture",
        "Invoices: Capture payment",
        &["id", "confirm"]
    ),
    op!("invoice.void", "Invoices: Void", &["id", "confirm"]),
    op!("invoice.sendEmail", "Invoices: Send email", &["id"]),
    op!(
        "invoice.comments",
        "Invoices: Comments",
        &["id", "outputMode"]
    ),
    op!("invoice.addComment", "Invoices: Add comment", COMMENT),
    op!(
        "invoice.refund",
        "Invoices: Refund",
        DOCUMENT,
        &["online", "confirm"]
    ),
    op!(
        "order.refund",
        "Orders: Offline refund",
        DOCUMENT,
        &["confirm"]
    ),
    op!(
        "creditMemo.list",
        "Credit memos: List",
        LIST,
        &["orderId", "since"]
    ),
    op!("creditMemo.get", "Credit memos: Get", &["id"]),
    op!("creditMemo.save", "Credit memos: Save entity", &["data"]),
    op!(
        "creditMemo.cancel",
        "Credit memos: Cancel",
        &["id", "confirm"]
    ),
    op!(
        "creditMemo.refund",
        "Credit memos: Refund entity",
        &["data", "online", "confirm"]
    ),
    op!("creditMemo.sendEmail", "Credit memos: Send email", &["id"]),
    op!(
        "creditMemo.comments",
        "Credit memos: Comments",
        &["id", "outputMode"]
    ),
    op!(
        "creditMemo.addComment",
        "Credit memos: Add comment",
        COMMENT
    ),
    op!("transaction.list", "Transactions: List", LIST, &["orderId"]),
    op!("transaction.get", "Transactions: Get", &["id"]),
    op!("product.list", "Products: List", LIST),
    op!("product.get", "Products: Get by SKU", &["sku"]),
    op!(
        "product.media",
        "Products: List media by SKU",
        &["sku", "outputMode"]
    ),
    op!("productType.list", "List types", SIMPLE_LIST),
    op!("productAttribute.list", "Product attributes: List", LIST),
    op!(
        "productAttribute.get",
        "Product attributes: Get",
        &["attributeCode"]
    ),
    op!("productAttributeType.list", "List types", SIMPLE_LIST),
    op!("productLinkType.list", "List link types", SIMPLE_LIST),
    op!("attributeSet.list", "List sets", LIST),
    op!("attributeSet.get", "Get set", &["id"]),
    op!("stock.list", "List stocks", LIST),
    op!("stock.get", "Get stock", &["id"]),
    op!(
        "stock.resolve",
        "Resolve stock by sales channel",
        &["salesChannelType", "salesChannelCode"]
    ),
    op!("source.list", "List sources", LIST),
    op!(
        "sourceSelectionAlgorithm.list",
        "List source selection algorithms",
        SIMPLE_LIST
    ),
    op!("cart.list", "Carts: List", LIST),
    op!("cart.get", "Carts: Get", &["id"]),
    op!("cart.totals", "Carts: Get totals", &["id"]),
    op!(
        "shipment.list",
        "Shipments: List",
        LIST,
        &["orderId", "since"]
    ),
    op!(
        "shipment.get",
        "Shipments: Get by ID or increment ID",
        &["id"]
    ),
    op!(
        "shipment.create",
        "Shipments: Create for order ID",
        &[
            "id",
            "shipItems",
            "tracks",
            "comment",
            "notify",
            "visibleOnFront",
            "appendComment"
        ]
    ),
    op!("shipment.label", "Shipments: Get label", &["id"]),
    op!("shipment.save", "Shipments: Save entity", &["data"]),
    op!(
        "shipment.addTrack",
        "Shipments: Add tracking number",
        &["id", "carrierCode", "trackTitle", "trackNumber"]
    ),
    op!("shipment.deleteTrack", "Delete tracking number", &["id"]),
    op!("shipment.sendEmail", "Shipments: Send email", &["id"]),
    op!(
        "shipment.comments",
        "Shipments: Comments",
        &["id", "outputMode"]
    ),
    op!(
        "shipment.addComment",
        "Shipments: Add comment",
        &["id", "comment", "notify", "visibleOnFront"]
    ),
    op!("taxClass.list", "Tax classes: List", LIST),
    op!("taxClass.get", "Tax classes: Get", &["id"]),
    op!("company.list", "B2B companies: List", LIST),
    op!("company.get", "B2B companies: Get", &["id"]),
    op!("company.create", "B2B companies: Create", &["data"]),
    op!("company.update", "B2B companies: Update", &["id", "data"]),
    op!("company.delete", "B2B companies: Delete", &["id"]),
    op!("companyRole.list", "List roles", LIST),
    op!("companyRole.get", "Get role", &["id"]),
    op!("companyCredit.get", "Get credit by company ID", &["id"]),
    op!(
        "companyCredit.history",
        "Credit history by company ID",
        LIST,
        &["id"]
    ),
    op!(
        "companyCredit.increase",
        "Increase balance (credit ID)",
        &[
            "id",
            "amount",
            "currency",
            "creditOperationType",
            "comment",
            "purchaseOrder"
        ]
    ),
    op!(
        "companyCredit.decrease",
        "Decrease balance (credit ID)",
        &[
            "id",
            "amount",
            "currency",
            "creditOperationType",
            "comment",
            "purchaseOrder"
        ]
    ),
    op!(
        "purchaseOrderCart.totals",
        "B2B purchase order carts: Get totals",
        &["id"]
    ),
    op!(
        "purchaseOrderCart.shippingMethods",
        "B2B purchase order carts: Estimate shipping methods",
        &["id", "addressId", "outputMode"]
    ),
    op!(
        "purchaseOrderCart.paymentInfo",
        "B2B purchase order carts: Get payment information",
        &["id"]
    ),
    op!("webhook.list", "Webhooks: List subscriptions", SIMPLE_LIST),
    op!(
        "webhook.supportedList",
        "Webhooks: List supported webhooks",
        SIMPLE_LIST
    ),
    op!(
        "webhook.get",
        "Webhooks: Get subscription by name",
        &["hookName"]
    ),
    op!("webhook.subscribe", "Webhooks: Subscribe", &["data"]),
    op!(
        "webhook.unsubscribe",
        "Webhooks: Unsubscribe by name",
        &["hookName"]
    ),
    op!(
        "event.checkConfiguration",
        "Adobe I/O Events: Check configuration",
        NONE
    ),
    op!(
        "event.supportedList",
        "Adobe I/O Events: List supported events",
        SIMPLE_LIST
    ),
    op!("eventProvider.list", "List providers", SIMPLE_LIST),
    op!("eventProvider.get", "Get provider", &["id"]),
    op!("eventProvider.create", "Create provider", &["data"]),
    op!("eventProvider.delete", "Delete provider", &["id"]),
    op!(
        "import.json",
        "Import: JSON",
        &[
            "importSource",
            "data",
            "entityType",
            "behavior",
            "validationStrategy",
            "allowedErrorCount"
        ]
    ),
    op!(
        "import.csv",
        "Import: CSV",
        &[
            "csvData",
            "entityType",
            "behavior",
            "validationStrategy",
            "allowedErrorCount",
            "fieldSeparator",
            "multiValueSeparator",
            "emptyValueConstant",
            "imagesFileDir"
        ]
    ),
];

pub fn find_operation(value: &str) -> Option<&'static Operation> {
    OPERATIONS.iter().find(|operation| operation.value == value)
}

/// Settings that apply to the whole node, validated once.
pub struct Settings {
    pub base_url: String,
    pub platform: Platform,
    pub store_code: Option<String>,
    pub operation: &'static Operation,
    pub execute_once: bool,
}

fn setting_str<'a>(config: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>> {
    match config.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.trim()).filter(|text| !text.is_empty())),
        _ => Err(Error::Config(format!("{name} must be a string"))),
    }
}

fn setting_bool(config: &Map<String, Value>, name: &str) -> Result<bool> {
    match config.get(name) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(Value::String(text)) if text == "true" || text == "false" => Ok(text == "true"),
        _ => Err(Error::Config(format!("{name} must be a boolean"))),
    }
}

/// The connection Wormation passes for the selected credential
/// (`config.credential`, plan 182): its Service URL and public fields.
/// Secrets never reach the plugin; the host adds the token.
/// The connection Wormation passes for the selected credential: its origin,
/// full Service URL (origin plus an optional base path), type and fields.
struct Connection<'a> {
    origin: String,
    url: String,
    kind: Option<&'a str>,
    fields: &'a Map<String, Value>,
}

fn connection(config: &Map<String, Value>) -> Result<Connection<'_>> {
    let missing =
        || Error::Config("select an Adobe Commerce connection (credential) on the node".into());
    let connection = config
        .get("credential")
        .and_then(Value::as_object)
        .ok_or_else(missing)?;
    let origin = connection
        .get("origin")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .ok_or_else(missing)?;
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    let fields = connection
        .get("fields")
        .and_then(Value::as_object)
        .unwrap_or_else(|| EMPTY.get_or_init(Map::new));
    let kind = connection.get("type").and_then(Value::as_str);
    let url = connection
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .unwrap_or(origin);
    Ok(Connection {
        origin: origin.to_owned(),
        url: url.trim_end_matches('/').to_owned(),
        kind,
        fields,
    })
}

impl Settings {
    pub fn parse(config: &Map<String, Value>) -> Result<Self> {
        let Connection {
            origin,
            url,
            kind,
            fields,
        } = connection(config)?;
        // The connection type decides the platform: `paas` (access token) or
        // `saas` (OAuth via Adobe IMS). A `platform` field is accepted as well.
        let platform = match kind.or(setting_str(fields, "platform")?) {
            None | Some("paas") => Platform::Paas,
            Some("saas") => Platform::Saas,
            Some(other) => {
                return Err(Error::Config(format!(
                    "unsupported connection type or platform '{other}'"
                )));
            }
        };
        let (base_url, store_code) = match platform {
            // The shop URL may include a subdirectory.
            Platform::Paas => (url, setting_str(fields, "store_code")?.map(str::to_owned)),
            Platform::Saas => {
                // A common mix-up: the Admin URL host from Cloud Manager.
                let host = origin.split("://").nth(1).unwrap_or_default();
                if let Some(region) = host.strip_suffix(".admin.commerce.adobe.com") {
                    return Err(Error::Config(format!(
                        "{origin} is the Admin URL; use the REST endpoint host https://{region}.api.commerce.adobe.com"
                    )));
                }
                // The REST endpoint from Cloud Manager already ends with the
                // instance ID. Older connections store it in `tenant_id`.
                if url != origin.trim_end_matches('/') {
                    return Self::finish(config, url, platform, None);
                }
                let tenant = match setting_str(fields, "instance_id")? {
                    Some(id) => id,
                    None => setting_str(fields, "tenant_id")?.ok_or_else(|| {
                        Error::Config(
                            "use the full REST endpoint from Cloud Manager as the connection URL"
                                .into(),
                        )
                    })?,
                };
                if !tenant
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                {
                    return Err(Error::Config(
                        "the SaaS instance ID may only contain letters, digits, '-' and '_'".into(),
                    ));
                }
                (format!("{}/{tenant}", origin.trim_end_matches('/')), None)
            }
        };
        Self::finish(config, base_url, platform, store_code)
    }

    fn finish(
        config: &Map<String, Value>,
        base_url: String,
        platform: Platform,
        store_code: Option<String>,
    ) -> Result<Self> {
        let selector = |key: &str, default| {
            if config
                .get("$expressions")
                .is_some_and(|e| e.get(key).is_some())
            {
                return Err(Error::Config(format!("{key} must be a fixed choice")));
            }
            match config.get(key) {
                None => Ok(default),
                Some(Value::String(value)) if !value.is_empty() => Ok(value.as_str()),
                _ => Err(Error::Config(format!("select a valid {key}"))),
            }
        };
        let value = selector("operation", DEFAULT_OPERATION)?;
        let operation = find_operation(value)
            .ok_or_else(|| Error::Config(format!("unknown operation '{value}'")))?;
        if selector("resource", DEFAULT_RESOURCE)? != operation.resource() {
            return Err(Error::Config(
                "choose a valid operation for resource".into(),
            ));
        }
        let execute_once = setting_bool(config, "executeOnce")?;
        Ok(Self {
            base_url,
            platform,
            store_code,
            operation,
            execute_once,
        })
    }
}

/// Reads a setting of the current operation for one input item.
pub struct Params<'a> {
    config: &'a Map<String, Value>,
    scope: Scope<'a>,
    operation: &'static Operation,
}

impl<'a> Params<'a> {
    pub fn new(
        config: &'a Map<String, Value>,
        item: &'a Value,
        index: usize,
        operation: &'static Operation,
    ) -> Self {
        Self {
            config,
            scope: Scope { item, index },
            operation,
        }
    }

    fn active(&self, name: &str) -> bool {
        self.operation.uses(name)
    }

    fn raw(&self, name: &str) -> Option<&'a Value> {
        if self.active(name) {
            self.config.get(name).filter(|value| !value.is_null())
        } else {
            None
        }
    }

    fn render(&self, text: &str) -> Result<String> {
        self.scope.render(text).map_err(Error::Execution)
    }

    /// A text setting with placeholders resolved; blank means unset.
    pub fn text(&self, name: &str) -> Result<Option<String>> {
        match self.raw(name) {
            None => Ok(None),
            Some(Value::String(text)) => {
                let rendered = self.render(text)?;
                let trimmed = rendered.trim();
                Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
            }
            Some(Value::Number(number)) => Ok(Some(number.to_string())),
            Some(Value::Bool(flag)) => Ok(Some(flag.to_string())),
            Some(_) => Err(Error::Config(format!("{name} must be a string"))),
        }
    }

    /// Like [`Params::text`] but keeps surrounding whitespace (CSV data, separators).
    pub fn text_raw(&self, name: &str) -> Result<Option<String>> {
        match self.raw(name) {
            None => Ok(None),
            Some(Value::String(text)) if text.is_empty() => Ok(None),
            Some(Value::String(text)) => self.render(text).map(Some),
            Some(Value::Number(number)) => Ok(Some(number.to_string())),
            Some(_) => Err(Error::Config(format!("{name} must be a string"))),
        }
    }

    pub fn required(&self, name: &str, label: &str) -> Result<String> {
        self.text(name)?.ok_or_else(|| {
            Error::Config(format!("{label} is required for {}", self.operation.value))
        })
    }

    /// A required identifier, percent-encoded for use as a URL path segment.
    pub fn segment(&self, name: &str, label: &str) -> Result<String> {
        Ok(encode_component(&self.required(name, label)?))
    }

    pub fn flag(&self, name: &str) -> Result<bool> {
        match self.raw(name) {
            None => Ok(false),
            Some(Value::Bool(flag)) => Ok(*flag),
            Some(Value::String(text)) => match self.render(text)?.trim() {
                "" | "false" | "0" => Ok(false),
                "true" | "1" => Ok(true),
                _ => Err(Error::Config(format!("{name} must be a boolean"))),
            },
            Some(_) => Err(Error::Config(format!("{name} must be a boolean"))),
        }
    }

    /// A non-negative integer setting.
    pub fn uint(&self, name: &str, default: u64, min: u64, max: u64) -> Result<u64> {
        let invalid =
            || Error::Config(format!("{name} must be an integer between {min} and {max}"));
        let value = match self.raw(name) {
            None => return Ok(default),
            Some(Value::Number(number)) => match number.as_u64() {
                Some(value) => value,
                None => match number.as_f64() {
                    Some(float) if float.fract() == 0.0 && float >= 0.0 => float as u64,
                    _ => return Err(invalid()),
                },
            },
            Some(Value::String(text)) => {
                let rendered = self.render(text)?;
                if rendered.trim().is_empty() {
                    return Ok(default);
                }
                rendered.trim().parse().map_err(|_| invalid())?
            }
            Some(_) => return Err(invalid()),
        };
        if (min..=max).contains(&value) {
            Ok(value)
        } else {
            Err(invalid())
        }
    }

    /// A JSON setting (code editor text or a JSON value) with placeholders
    /// resolved in every string.
    pub fn json(&self, name: &str) -> Result<Option<Value>> {
        let value = match self.raw(name) {
            None => return Ok(None),
            Some(Value::String(text)) => {
                if text.trim().is_empty() {
                    return Ok(None);
                }
                serde_json::from_str::<Value>(text)
                    .map_err(|error| Error::Config(format!("{name} must be valid JSON: {error}")))?
            }
            Some(other) => other.clone(),
        };
        self.scope
            .render_json(&value)
            .map(Some)
            .map_err(Error::Execution)
    }

    pub fn json_object(&self, name: &str, label: &str) -> Result<Map<String, Value>> {
        match self.json(name)? {
            Some(Value::Object(map)) => Ok(map),
            Some(_) => Err(Error::Config(format!("{label} must be a JSON object"))),
            None => Err(Error::Config(format!(
                "{label} is required for {}",
                self.operation.value
            ))),
        }
    }

    pub fn select(&self, name: &str, allowed: &[&str], default: &str) -> Result<String> {
        let value = self.text(name)?.unwrap_or_else(|| default.to_owned());
        if allowed.contains(&value.as_str()) {
            Ok(value)
        } else {
            Err(Error::Config(format!(
                "{name} must be one of: {}",
                allowed.join(", ")
            )))
        }
    }

    pub fn key_values(&self, name: &str) -> Result<Vec<(String, String)>> {
        let invalid = || Error::Config(format!("{name} must be a list of {{name, value}} pairs"));
        let Some(value) = self.raw(name) else {
            return Ok(Vec::new());
        };
        let entries = value.as_array().ok_or_else(invalid)?;
        let mut pairs = Vec::new();
        for entry in entries {
            let object = entry.as_object().ok_or_else(invalid)?;
            let key = object
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(invalid)?;
            let value = match object.get("value") {
                Some(Value::String(text)) => self.render(text)?,
                Some(Value::Number(number)) => number.to_string(),
                Some(Value::Bool(flag)) => flag.to_string(),
                None | Some(Value::Null) => String::new(),
                _ => return Err(invalid()),
            };
            let key = self.render(key)?;
            if !key.trim().is_empty() {
                pairs.push((key.trim().to_owned(), value));
            }
        }
        Ok(pairs)
    }

    fn output_mode(&self) -> Result<OutputMode> {
        Ok(
            match self
                .select("outputMode", &["split", "raw"], "split")?
                .as_str()
            {
                "raw" => OutputMode::Raw,
                _ => OutputMode::Split,
            },
        )
    }

    /// Filters and sort orders from the generic settings.
    fn criteria(&self) -> Result<Criteria> {
        let groups = match self.text_raw("filters")? {
            Some(text) => search::parse_filter_groups(&text).map_err(Error::Config)?,
            None => Vec::new(),
        };
        let sorts = match self.text("sort")? {
            Some(text) => search::parse_sort(&text).map_err(Error::Config)?,
            None => Vec::new(),
        };
        Ok(Criteria {
            groups,
            sorts,
            ..Criteria::default()
        })
    }

    fn paging(&self) -> Result<Paging> {
        Ok(Paging {
            return_all: self.flag("returnAll")?,
            limit: self.uint("limit", 1000, 1, 100_000)?,
            page: self.uint("page", 1, 1, 1_000_000)?,
            page_size: self.uint("pageSize", 20, 1, 10_000)?,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputMode {
    /// One output item per list entry.
    Split,
    /// The response as a single item.
    Raw,
}

struct Paging {
    return_all: bool,
    limit: u64,
    page: u64,
    page_size: u64,
}

fn wrap(value: Value, scalar_key: &str) -> Value {
    match value {
        Value::Object(_) => value,
        other => Value::Object(Map::from_iter([(scalar_key.to_owned(), other)])),
    }
}

/// One budget per execution. Count the exact JSON encoding before allocating
/// the per-element objects, including wrapping, escaping and separators.
#[derive(Default)]
struct RestBudget {
    items: usize,
    bytes: usize,
}

impl RestBudget {
    fn emit(&mut self, value: Value, mode: &str) -> Result<Vec<Value>> {
        let rows = match (mode, value) {
            ("direct", Value::Null) => vec![json!({})],
            ("direct", Value::Array(items)) => items,
            ("direct", value) => vec![value],
            ("split", value) => legacy_rows(value, OutputMode::Split),
            (_, value) => legacy_rows(value, OutputMode::Raw),
        };
        if rows.len() > 100_000 - self.items {
            return Err(Error::Execution(
                "Custom REST output exceeds 100,000 items".into(),
            ));
        }
        for row in &rows {
            self.bytes += usize::from(self.items != 0);
            if !row.is_object() {
                self.bytes += r#"{"value":}"#.len();
            }
            serde_json::to_writer(&mut *self, row).map_err(|e| Error::Execution(e.to_string()))?;
            if self.bytes + "[]".len() > 16 * 1024 * 1024 {
                return Err(Error::Execution("Custom REST output exceeds 16 MiB".into()));
            }
            self.items += 1;
        }
        Ok(rows.into_iter().map(|row| wrap(row, "value")).collect())
    }
}

impl std::io::Write for RestBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Named operations and saved custom requests share these projections.
/// Leave list entries unwrapped until their count and size can be checked.
fn legacy_rows(value: Value, mode: OutputMode) -> Vec<Value> {
    match (mode, value) {
        (OutputMode::Split, Value::Object(mut map))
            if map.get("items").is_some_and(Value::is_array) =>
        {
            match map.remove("items") {
                Some(Value::Array(items)) => items,
                _ => unreachable!(),
            }
        }
        (OutputMode::Split, Value::Array(items)) => items,
        (OutputMode::Raw, array @ Value::Array(_)) => vec![wrap(array, "items")],
        (_, other) => vec![wrap(other, "result")],
    }
}

fn emit(value: Value, mode: OutputMode, scalar_key: &str) -> Vec<Value> {
    legacy_rows(value, mode)
        .into_iter()
        .map(|item| wrap(item, scalar_key))
        .collect()
}

fn items_of(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        Value::Object(mut map) => match map.remove("items") {
            Some(Value::Array(items)) => items,
            _ => vec![Value::Object(map)],
        },
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

/// Compares an entity ID from a response (number or string) with a setting.
fn id_matches(value: &Value, id: &str) -> bool {
    match value {
        Value::String(text) => text == id,
        Value::Number(number) => number.to_string() == id,
        _ => false,
    }
}

fn id_value(id: &str) -> Value {
    id.parse::<i64>()
        .map(Value::from)
        .unwrap_or_else(|_| Value::String(id.to_owned()))
}

/// Shapes the scalar result of an action (`true`, a new entity ID, ...).
fn action(id_key: &str, id: &str, result: Value) -> Vec<Value> {
    let mut map = Map::new();
    map.insert(id_key.to_owned(), id_value(id));
    match result {
        Value::Object(object) => {
            map.extend(object);
        }
        other => {
            map.insert("result".to_owned(), other);
        }
    }
    vec![Value::Object(map)]
}

fn not_found_hint(error: ApiError, endpoint: &str, requirement: &str) -> Error {
    if error.status == Some(404) {
        Error::Execution(format!(
            "{error}. The endpoint \"{endpoint}\" was not found: {requirement}"
        ))
    } else {
        error.into()
    }
}

fn is_client_error(error: &ApiError) -> bool {
    error
        .status
        .is_some_and(|status| (400..500).contains(&status))
}

pub struct Runner<'c, 't, T: Transport> {
    pub client: &'c mut Client<'t, T>,
    rest_budget: &'c mut RestBudget,
}

impl<T: Transport> Runner<'_, '_, T> {
    /// GET a `searchCriteria` endpoint and handle pagination.
    fn search(
        &mut self,
        endpoint: &str,
        p: &Params,
        mut criteria: Criteria,
        extra: &[(String, String)],
    ) -> Result<Vec<Value>> {
        let mode = p.output_mode()?;
        let paging = p.paging()?;
        let mut query = extra.to_vec();
        if let Some(fields) = p.text("fields")? {
            query.push(("fields".into(), fields));
        }
        if !paging.return_all {
            criteria.page = Some(paging.page);
            criteria.page_size = Some(paging.page_size);
            let mut params = criteria.to_params();
            params.extend(query);
            let response = self.client.get(endpoint, &params)?;
            return Ok(emit(response, mode, "value"));
        }

        let mut all = Vec::new();
        let mut total = None;
        let mut page = 1;
        loop {
            criteria.page = Some(page);
            criteria.page_size = Some(paging.page_size);
            let mut params = criteria.to_params();
            params.extend(query.iter().cloned());
            let response = self.client.get(endpoint, &params)?;
            total = response
                .get("total_count")
                .and_then(Value::as_u64)
                .or(total);
            let items = items_of(response);
            let received = items.len() as u64;
            all.extend(items);
            if received < paging.page_size
                || all.len() as u64 >= paging.limit
                || total.is_some_and(|total| all.len() as u64 >= total)
                || page >= 10_000
            {
                break;
            }
            page += 1;
        }
        all.truncate(paging.limit as usize);
        Ok(match mode {
            OutputMode::Split => all.into_iter().map(|item| wrap(item, "value")).collect(),
            OutputMode::Raw => vec![json!({ "items": all, "total_count": total.unwrap_or(0) })],
        })
    }

    /// GET an endpoint returning a plain array and apply criteria locally
    /// (websites, store groups, store views).
    fn local_list(&mut self, endpoint: &str, p: &Params) -> Result<Vec<Value>> {
        let mode = p.output_mode()?;
        let paging = p.paging()?;
        let mut criteria = p.criteria()?;
        if !paging.return_all {
            criteria.page = Some(paging.page);
            criteria.page_size = Some(paging.page_size);
        }
        let mut items = search::apply_local(items_of(self.client.get(endpoint, &[])?), &criteria);
        if paging.return_all {
            items.truncate(paging.limit as usize);
        }
        Ok(emit(Value::Array(items), mode, "value"))
    }

    fn local_find(&mut self, endpoint: &str, id: &str, what: &str) -> Result<Map<String, Value>> {
        items_of(self.client.get(endpoint, &[])?)
            .into_iter()
            .find_map(|item| match item {
                Value::Object(map) if map.get("id").is_some_and(|value| id_matches(value, id)) => {
                    Some(map)
                }
                _ => None,
            })
            .ok_or_else(|| Error::Execution(format!("{what} {id} not found")))
    }

    fn local_search(&mut self, endpoint: &str, p: &Params) -> Result<Vec<Value>> {
        let query = p.required("query", "Search query")?;
        let mode = p.output_mode()?;
        let matches: Vec<Value> = items_of(self.client.get(endpoint, &[])?)
            .into_iter()
            .filter(|item| {
                ["code", "name"].iter().any(|field| {
                    item.get(*field)
                        .and_then(Value::as_str)
                        .is_some_and(|value| value.contains(query.as_str()))
                })
            })
            .collect();
        Ok(emit(Value::Array(matches), mode, "value"))
    }

    /// PUT `{key: {...current, ...data, id}}`, like the CLI's edit prompts.
    fn local_update(
        &mut self,
        list_endpoint: &str,
        endpoint: &str,
        key: &str,
        p: &Params,
        what: &str,
    ) -> Result<Vec<Value>> {
        let id = p.required("id", "ID")?;
        let data = p.json_object("data", "Data")?;
        let mut entity = self.local_find(list_endpoint, &id, what)?;
        entity.extend(data);
        entity.insert("id".into(), id_value(&id));
        let result = self.client.put(
            &format!("{endpoint}/{}", encode_component(&id)),
            &json!({ key: entity }),
        )?;
        Ok(emit(result, OutputMode::Raw, "result"))
    }

    fn delete(&mut self, endpoint: &str, p: &Params) -> Result<Vec<Value>> {
        let id = p.required("id", "ID")?;
        let result = self
            .client
            .delete(&format!("{endpoint}/{}", encode_component(&id)))?;
        Ok(action("id", &id, result))
    }

    fn get_by_id(&mut self, endpoint: &str, p: &Params) -> Result<Vec<Value>> {
        let id = p.segment("id", "ID")?;
        let result = self.client.get(&format!("{endpoint}/{id}"), &[])?;
        Ok(emit(result, OutputMode::Raw, "result"))
    }

    fn simple_list(&mut self, endpoint: &str, p: &Params, scalar_key: &str) -> Result<Vec<Value>> {
        let mode = p.output_mode()?;
        Ok(emit(self.client.get(endpoint, &[])?, mode, scalar_key))
    }

    /// Runs the operation for one input item (or once for all items).
    pub fn run(&mut self, p: &Params, all_items: &[Value]) -> Result<Vec<Value>> {
        if p.active("confirm") && !p.flag("confirm")? {
            return Err(Error::Config(format!(
                "Confirm financial action for {}",
                p.operation.value
            )));
        }
        if let Some(collection) = p.operation.document() {
            return self.run_document(p, all_items, collection);
        }
        self.dispatch(p, all_items)
    }

    fn dispatch(&mut self, p: &Params, all_items: &[Value]) -> Result<Vec<Value>> {
        let op = p.operation.value;
        match op {
            "rest.request" => self.rest_request(p),
            "connection.test" => {
                let views = self.client.get("V1/store/storeViews", &[])?;
                let count = views.as_array().map_or(0, Vec::len);
                Ok(vec![json!({ "ok": true, "storeViews": count })])
            }
            "module.list" => self.simple_list("V1/modules", p, "module"),

            "website.list" => self.local_list("V1/store/websites", p),
            "website.get" => {
                let id = p.required("id", "ID")?;
                Ok(vec![Value::Object(self.local_find(
                    "V1/store/websites",
                    &id,
                    "Website",
                )?)])
            }
            "website.search" => self.local_search("V1/store/websites", p),
            "website.update" => self.local_update(
                "V1/store/websites",
                "V1/store/websites",
                "website",
                p,
                "Website",
            ),
            "website.delete" => self.delete("V1/store/websites", p),
            "storeGroup.list" => self.local_list("V1/store/storeGroups", p),
            "storeGroup.get" => {
                let id = p.required("id", "ID")?;
                Ok(vec![Value::Object(self.local_find(
                    "V1/store/storeGroups",
                    &id,
                    "Store group",
                )?)])
            }
            "storeGroup.search" => self.local_search("V1/store/storeGroups", p),
            "storeGroup.update" => self.local_update(
                "V1/store/storeGroups",
                "V1/store/storeGroups",
                "group",
                p,
                "Store group",
            ),
            "storeGroup.delete" => self.delete("V1/store/storeGroups", p),
            "storeView.list" => self.local_list("V1/store/storeViews", p),
            "storeView.get" => {
                let id = p.required("id", "ID")?;
                Ok(vec![Value::Object(self.local_find(
                    "V1/store/storeViews",
                    &id,
                    "Store view",
                )?)])
            }
            "storeView.search" => self.local_search("V1/store/storeViews", p),
            "storeView.update" => self.local_update(
                "V1/store/storeViews",
                "V1/store/storeViews",
                "store",
                p,
                "Store view",
            ),
            "storeView.delete" => self.delete("V1/store/storeViews", p),
            "storeConfig.list" => self.simple_list("V1/store/storeConfigs", p, "value"),
            "customerGroup.get" => self.get_by_id("V1/customerGroups", p),
            "country.list" => self.simple_list("V1/directory/countries", p, "value"),
            "currency.info" => Ok(vec![self.client.get("V1/directory/currency", &[])?]),
            "country.get" | "region.list" => {
                let country = self.client.get(
                    &format!(
                        "V1/directory/countries/{}",
                        p.segment("code", "Country code")?
                    ),
                    &[],
                )?;
                if op == "country.get" {
                    Ok(vec![country])
                } else {
                    Ok(emit(
                        country
                            .get("available_regions")
                            .cloned()
                            .unwrap_or(json!([])),
                        p.output_mode()?,
                        "value",
                    ))
                }
            }
            "locale.list" | "timezone.list" => self.stores(p),
            _ if op.starts_with("store") || op.starts_with("website.") => self.stores(p),
            _ if op.starts_with("category") => self.categories(p),

            "customer.list" => self.search("V1/customers/search", p, p.criteria()?, &[]),
            "customer.search" => {
                let query = p.required("query", "Search query")?;
                let mut criteria = Criteria::default();
                criteria.add_filter("email", &format!("%{query}%"), "like");
                self.search("V1/customers/search", p, criteria, &[])
            }
            "customer.get" => self.get_by_id("V1/customers", p),
            "customer.create" => {
                let mut data = p.json_object("data", "Data")?;
                let body = if data.contains_key("customer") {
                    Value::Object(data)
                } else {
                    let password = data.remove("password");
                    let mut body = json!({ "customer": data });
                    if let Some(password) = password {
                        body["password"] = password;
                    }
                    body
                };
                Ok(emit(
                    self.client.post("V1/customers", &body)?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "customer.update" => {
                let id = p.segment("id", "ID")?;
                let data = p.json_object("data", "Data")?;
                let data = match data.get("customer") {
                    Some(Value::Object(inner)) => inner.clone(),
                    _ => data,
                };
                let mut current = match self.client.get(&format!("V1/customers/{id}"), &[])? {
                    Value::Object(map) => map,
                    _ => return Err(Error::Execution(format!("Customer {id} not found"))),
                };
                current.extend(data);
                let result = self.client.put(
                    &format!("V1/customers/{id}"),
                    &json!({ "customer": current }),
                )?;
                Ok(emit(result, OutputMode::Raw, "result"))
            }
            "customer.delete" => self.delete("V1/customers", p),
            "customer.confirm" => self.customer_confirm(p),
            "customerGroup.list" => self.search("V1/customerGroups/search", p, p.criteria()?, &[]),

            "order.list" => {
                let mut criteria = p.criteria()?;
                for (setting, field, condition) in [
                    ("status", "status", "eq"),
                    ("state", "state", "eq"),
                    ("since", "updated_at", "gteq"),
                    ("customerEmail", "customer_email", "eq"),
                    ("storeId", "store_id", "eq"),
                    ("dateFrom", "created_at", "gteq"),
                    ("dateTo", "created_at", "lteq"),
                ] {
                    if let Some(value) = p.text(setting)? {
                        criteria.add_filter(field, &value, condition);
                    }
                }
                self.search("V1/orders", p, criteria, &[])
            }
            "order.latest" => {
                let mut criteria = Criteria::default();
                criteria.add_sort("created_at", "DESC");
                self.search("V1/orders", p, criteria, &[])
            }
            "order.search" => {
                let query = p.required("query", "Search query")?;
                let mut criteria = Criteria::default();
                criteria.add_filter("increment_id", &format!("%{query}%"), "like");
                self.search("V1/orders", p, criteria, &[])
            }
            "order.get" => self.order_get(p),
            "orderStatus.list" | "orderState.list" | "order.statusHistory" => self.statuses(p),
            "order.addComment" | "order.setStatus" => {
                let id = p.required("id", "Order ID")?;
                let mut history = json!({
                    "comment": p.text("comment")?.unwrap_or_default(),
                    "is_customer_notified": u8::from(p.flag("notify")?),
                    "is_visible_on_front": u8::from(p.flag("visibleOnFront")?),
                });
                if op == "order.setStatus" {
                    history["status"] = json!(p.required("status", "Status")?);
                } else if let Some(status) = p.text("status")? {
                    history["status"] = Value::String(status);
                }
                let result = self.client.post(
                    &format!("V1/orders/{}/comments", encode_component(&id)),
                    &json!({ "statusHistory": history }),
                )?;
                Ok(action("orderId", &id, result))
            }
            "order.cancel" | "order.hold" | "order.unhold" => {
                let id = p.required("id", "Order ID")?;
                let verb = op.trim_start_matches("order.");
                let result = self.client.post(
                    &format!("V1/orders/{}/{verb}", encode_component(&id)),
                    &json!({}),
                )?;
                Ok(action("orderId", &id, result))
            }

            "product.list" => {
                let mut criteria = p.criteria()?;
                if criteria.sorts.is_empty() {
                    criteria.add_sort("entity_id", "ASC");
                }
                self.search("V1/products", p, criteria, &[])
            }
            "product.get" => {
                let sku = p.segment("sku", "SKU")?;
                Ok(emit(
                    self.client.get(&format!("V1/products/{sku}"), &[])?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "product.media" => {
                let sku = p.segment("sku", "SKU")?;
                self.simple_list(&format!("V1/products/{sku}/media"), p, "value")
            }
            "productType.list" => self.simple_list("V1/products/types", p, "value"),
            "productAttribute.list" => {
                let mut criteria = p.criteria()?;
                if criteria.sorts.is_empty() {
                    criteria.add_sort("attribute_code", "ASC");
                }
                self.search("V1/products/attributes", p, criteria, &[])
            }
            "productAttribute.get" => {
                let code = p.segment("attributeCode", "Attribute code")?;
                Ok(emit(
                    self.client
                        .get(&format!("V1/products/attributes/{code}"), &[])?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "productAttributeType.list" => {
                self.simple_list("V1/products/attributes/types", p, "value")
            }
            "productLinkType.list" => self.simple_list("V1/products/links/types", p, "value"),

            "attributeSet.list" => self.search("V1/eav/attribute-sets/list", p, p.criteria()?, &[]),
            "attributeSet.get" => self.get_by_id("V1/eav/attribute-sets", p),

            "stock.list" => self.search("V1/inventory/stocks", p, p.criteria()?, &[]),
            "stock.get" => self.get_by_id("V1/inventory/stocks", p),
            "stock.resolve" => {
                let kind = encode_component(
                    &p.text("salesChannelType")?
                        .unwrap_or_else(|| "website".into()),
                );
                let code = p.segment("salesChannelCode", "Sales channel code")?;
                Ok(emit(
                    self.client
                        .get(&format!("V1/inventory/stock-resolver/{kind}/{code}"), &[])?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "source.list" => self.search("V1/inventory/sources", p, p.criteria()?, &[]),
            "sourceSelectionAlgorithm.list" => {
                self.simple_list("V1/inventory/source-selection-algorithm-list", p, "value")
            }

            "cart.list" => self.search("V1/carts/search", p, p.criteria()?, &[]),
            "cart.get" => self.get_by_id("V1/carts", p),
            "cart.totals" => {
                let id = p.segment("id", "Cart ID")?;
                Ok(emit(
                    self.client.get(&format!("V1/carts/{id}/totals"), &[])?,
                    OutputMode::Raw,
                    "result",
                ))
            }

            "shipment.list" => self.sales_list(p, "shipments"),
            "shipment.get" => self.shipment_get(p),
            "shipment.create" => {
                let id = p.required("id", "Order ID")?;
                let mut body = json!({
                    "notify": p.flag("notify")?,
                    "appendComment": p.flag("appendComment")?,
                });
                // Mage-OS rejects a shipment with an empty comment object.
                if let Some(comment) = p.text("comment")? {
                    body["comment"] = json!({
                        "extension_attributes": {},
                        "comment": comment,
                        "is_visible_on_front": u8::from(p.flag("visibleOnFront")?),
                    });
                }
                for (setting, key) in [("tracks", "tracks"), ("shipItems", "items")] {
                    match p.json(setting)? {
                        Some(Value::Array(list)) => body[key] = Value::Array(list),
                        Some(_) => {
                            return Err(Error::Config(format!("{setting} must be a JSON array")));
                        }
                        None => {}
                    }
                }
                let result = self
                    .client
                    .post(&format!("V1/order/{}/ship", encode_component(&id)), &body)?;
                Ok(vec![
                    json!({ "orderId": id_value(&id), "shipmentId": result }),
                ])
            }
            "shipment.label" => {
                let id = p.required("id", "Shipment ID")?;
                let label = self
                    .client
                    .get(&format!("V1/shipment/{}/label", encode_component(&id)), &[])?;
                Ok(vec![json!({ "shipmentId": id_value(&id), "label": label })])
            }
            "shipment.addTrack" => {
                let id = p.required("id", "Shipment ID")?;
                let carrier = p.required("carrierCode", "Carrier code")?;
                let number = p.required("trackNumber", "Tracking number")?;
                let title = p.text("trackTitle")?.unwrap_or_else(|| carrier.clone());
                // Magento's track validator requires order_id: resolve it from the shipment.
                let shipment = self
                    .client
                    .get(&format!("V1/shipment/{}", encode_component(&id)), &[])?;
                let body = json!({
                    "entity": {
                        "order_id": shipment.get("order_id").cloned().unwrap_or(Value::Null),
                        "parent_id": id_value(&id),
                        "carrier_code": carrier,
                        "title": title,
                        "track_number": number,
                    }
                });
                let result = self.client.post("V1/shipment/track", &body)?;
                Ok(action("shipmentId", &id, result))
            }
            "shipment.sendEmail" => {
                let id = p.required("id", "Shipment ID")?;
                let result = self.client.post(
                    &format!("V1/shipment/{}/emails", encode_component(&id)),
                    &json!({}),
                )?;
                Ok(action("shipmentId", &id, result))
            }
            "shipment.addComment" => {
                let id = p.required("id", "Shipment ID")?;
                let body = json!({
                    "entity": {
                        "parent_id": id_value(&id),
                        "comment": p.required("comment", "Comment")?,
                        "is_visible_on_front": u8::from(p.flag("visibleOnFront")?),
                        "is_customer_notified": u8::from(p.flag("notify")?),
                    }
                });
                let result = self.client.post(
                    &format!("V1/shipment/{}/comments", encode_component(&id)),
                    &body,
                )?;
                Ok(action("shipmentId", &id, result))
            }

            "taxClass.list" => self.search("V1/taxClasses/search", p, p.criteria()?, &[]),
            "taxClass.get" => self.get_by_id("V1/taxClasses", p),

            "company.list" => self.search("V1/company", p, p.criteria()?, &[]),
            "company.get" => self.get_by_id("V1/company", p),
            "company.create" => {
                let data = p.json_object("data", "Data")?;
                let body = if data.contains_key("company") {
                    Value::Object(data)
                } else {
                    json!({ "company": data })
                };
                Ok(emit(
                    self.client.post("V1/company", &body)?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "company.update" => {
                let id = p.segment("id", "Company ID")?;
                let data = p.json_object("data", "Data")?;
                let data = match data.get("company") {
                    Some(Value::Object(inner)) => inner.clone(),
                    _ => data,
                };
                let mut current = match self.client.get(&format!("V1/company/{id}"), &[])? {
                    Value::Object(map) => map,
                    _ => return Err(Error::Execution(format!("Company {id} not found"))),
                };
                current.extend(data);
                let result = self
                    .client
                    .put(&format!("V1/company/{id}"), &json!({ "company": current }))?;
                Ok(emit(result, OutputMode::Raw, "result"))
            }
            "company.delete" => self.delete("V1/company", p),
            "companyRole.list" => self.search("V1/company/role", p, p.criteria()?, &[]),
            "companyRole.get" => self.get_by_id("V1/company/role", p),
            "companyCredit.get" => {
                let id = p.segment("id", "Company ID")?;
                Ok(emit(
                    self.client
                        .get(&format!("V1/companyCredits/company/{id}"), &[])?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "companyCredit.history" => {
                let id = p.segment("id", "Company ID")?;
                let credit = self
                    .client
                    .get(&format!("V1/companyCredits/company/{id}"), &[])?;
                let credit_id = match credit.get("id") {
                    Some(Value::Number(number)) => number.to_string(),
                    Some(Value::String(text)) => text.clone(),
                    _ => {
                        return Err(Error::Execution(format!(
                            "Could not find credit profile for company {id}"
                        )));
                    }
                };
                let mut criteria = p.criteria()?;
                criteria.add_filter("company_credit_id", &credit_id, "eq");
                self.search("V1/companyCredits/history", p, criteria, &[])
            }
            "companyCredit.increase" | "companyCredit.decrease" => {
                self.company_credit(p, op == "companyCredit.increase")
            }

            "purchaseOrderCart.totals" => {
                let id = p.segment("id", "Cart ID")?;
                Ok(emit(
                    self.client
                        .get(&format!("V1/purchase-order-carts/{id}/totals"), &[])?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "purchaseOrderCart.shippingMethods" => {
                let id = p.segment("id", "Cart ID")?;
                let address = p.required("addressId", "Address ID")?;
                let result = self.client.post(
                    &format!(
                        "V1/purchase-order-carts/{id}/estimate-shipping-methods-by-address-id"
                    ),
                    &json!({ "addressId": id_value(&address) }),
                )?;
                Ok(emit(result, p.output_mode()?, "value"))
            }
            "purchaseOrderCart.paymentInfo" => {
                let id = p.segment("id", "Cart ID")?;
                Ok(emit(
                    self.client.get(
                        &format!("V1/purchase-order-carts/{id}/payment-information"),
                        &[],
                    )?,
                    OutputMode::Raw,
                    "result",
                ))
            }

            "webhook.list" => self.simple_list("V1/webhooks/list", p, "value"),
            "webhook.supportedList" => self.simple_list("V1/webhooks/supportedList", p, "value"),
            "webhook.get" => {
                let name = p.required("hookName", "Webhook name")?;
                let matches: Vec<Value> = items_of(self.client.get("V1/webhooks/list", &[])?)
                    .into_iter()
                    .filter(|hook| {
                        hook.get("hook_name").and_then(Value::as_str) == Some(name.as_str())
                    })
                    .collect();
                if matches.is_empty() {
                    return Err(Error::Execution(format!("Webhook \"{name}\" not found")));
                }
                Ok(matches)
            }
            "webhook.subscribe" => {
                let data = p.json_object("data", "Data")?;
                let body = if data.contains_key("webhook") {
                    Value::Object(data)
                } else {
                    json!({ "webhook": data })
                };
                let result = self.client.post("V1/webhooks/subscribe", &body)?;
                Ok(emit(result, OutputMode::Raw, "result"))
            }
            "webhook.unsubscribe" => {
                let name = p.required("hookName", "Webhook name")?;
                let webhook = items_of(self.client.get("V1/webhooks/list", &[])?)
                    .into_iter()
                    .find(|hook| {
                        hook.get("hook_name").and_then(Value::as_str) == Some(name.as_str())
                    })
                    .ok_or_else(|| Error::Execution(format!("Webhook \"{name}\" not found")))?;
                let result = self
                    .client
                    .post("V1/webhooks/unsubscribe", &json!({ "webhook": webhook }))?;
                Ok(action("hookName", &name, result))
            }

            "event.checkConfiguration" => {
                let result = self
                    .client
                    .get("V1/adobe_io_events/check_configuration", &[])
                    .map_err(|e| {
                        not_found_hint(
                            e,
                            "V1/adobe_io_events/check_configuration",
                            "install and configure the Adobe I/O Events for Adobe Commerce module",
                        )
                    })?;
                Ok(emit(result, OutputMode::Raw, "result"))
            }
            "event.supportedList" => self.simple_list("V1/eventing/supportedList", p, "event"),
            "eventProvider.list" => self.simple_list("V1/eventing/eventProvider", p, "value"),
            "eventProvider.get" => {
                let id = p.required("id", "Provider ID")?;
                let found = items_of(self.client.get("V1/eventing/eventProvider", &[])?)
                    .into_iter()
                    .find(|provider| match provider.get("id") {
                        Some(value) => id_matches(value, &id),
                        None => false,
                    })
                    .ok_or_else(|| Error::Execution(format!("Event Provider '{id}' not found")))?;
                Ok(vec![found])
            }
            "eventProvider.create" => {
                let data = p.json_object("data", "Data")?;
                let mut body = if data.contains_key("eventProvider") {
                    Value::Object(data)
                } else {
                    json!({ "eventProvider": data })
                };
                // The workspace configuration is sent as a JSON string.
                if let Some(config) = body["eventProvider"].get_mut("workspace_configuration")
                    && !config.is_string()
                    && !config.is_null()
                {
                    *config = Value::String(config.to_string());
                }
                Ok(emit(
                    self.client.post("V1/eventing/eventProvider", &body)?,
                    OutputMode::Raw,
                    "result",
                ))
            }
            "eventProvider.delete" => self.delete("V1/eventing/eventProvider", p),

            "import.json" => self.import_json(p, all_items),
            "import.csv" => self.import_csv(p),
            _ if matches!(
                op.split_once('.').map(|s| s.0),
                Some("order" | "orderItem" | "invoice" | "creditMemo" | "shipment" | "transaction")
            ) =>
            {
                self.sales(p)
            }
            _ => Err(Error::Config(format!("unsupported operation '{op}'"))),
        }
    }

    fn rest_request(&mut self, p: &Params) -> Result<Vec<Value>> {
        // New nodes initialize both selectors, including the hidden list
        // default. Only fall back to outputMode for older configurations.
        let selector = if p.raw("restOutputMode").is_some() {
            "restOutputMode"
        } else {
            "outputMode"
        };
        let mode = p.select(selector, &["direct", "split", "raw"], "direct")?;
        let method = p.select("method", &["GET", "POST", "PUT", "DELETE", "PATCH"], "GET")?;
        let path = p.required("path", "Path")?;
        if path.contains("://") || path.starts_with("//") {
            return Err(Error::Config(
                "path must be relative to the REST base, e.g. V1/products".into(),
            ));
        }
        let path: String = path.trim_start_matches('/').to_owned();
        let mut query = Vec::new();
        let criteria = p.criteria()?;
        if !criteria.groups.is_empty() || !criteria.sorts.is_empty() {
            let mut criteria = criteria;
            criteria.page = Some(p.uint("page", 1, 1, 1_000_000)?);
            criteria.page_size = Some(p.uint("pageSize", 20, 1, 10_000)?);
            query.extend(criteria.to_params());
        }
        query.extend(p.key_values("queryParams")?);
        let body = match method.as_str() {
            "GET" | "DELETE" => None,
            _ => Some(p.json("data")?.unwrap_or_else(|| json!({}))),
        };
        let result = self.client.request(&method, &path, &query, body.as_ref())?;
        self.rest_budget.emit(result, &mode)
    }

    fn customer_confirm(&mut self, p: &Params) -> Result<Vec<Value>> {
        let (email, website_id) = match p.text("id")? {
            Some(id) => {
                let customer = self
                    .client
                    .get(&format!("V1/customers/{}", encode_component(&id)), &[])
                    .map_err(|e| {
                        if is_client_error(&e) {
                            Error::Execution(format!("Customer {id} not found"))
                        } else {
                            e.into()
                        }
                    })?;
                let email = customer
                    .get("email")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let website = customer
                    .get("website_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(1);
                (email, website)
            }
            None => {
                let email = p.required("email", "Email (or a customer ID)")?;
                let website = p.uint("websiteId", 1, 0, u32::MAX.into())? as i64;
                (email, website)
            }
        };
        let mut body = json!({ "email": email, "websiteId": website_id });
        if let Some(url) = p.text("redirectUrl")? {
            body["redirectUrl"] = Value::String(url);
        }
        match self.client.post("V1/customers/confirm", &body) {
            Ok(result) => Ok(vec![
                json!({ "email": email, "websiteId": website_id, "result": result, "message": format!("Confirmation email sent to {email}") }),
            ]),
            Err(error)
                if error.status == Some(400) && error.message == "Confirmation isn't needed." =>
            {
                Ok(vec![
                    json!({ "email": email, "websiteId": website_id, "result": false, "message": error.message }),
                ])
            }
            Err(error) => Err(error.into()),
        }
    }

    fn order_get(&mut self, p: &Params) -> Result<Vec<Value>> {
        let id = p.required("id", "Order ID or increment ID")?;
        match self
            .client
            .get(&format!("V1/orders/{}", encode_component(&id)), &[])
        {
            Ok(order) => Ok(vec![order]),
            Err(error) if is_client_error(&error) => {
                crate::telemetry::fallback();
                let mut criteria = Criteria::default();
                criteria.add_filter("increment_id", &id, "eq");
                let found = self.client.get("V1/orders", &criteria.to_params())?;
                let entity_id = items_of(found)
                    .first()
                    .and_then(|order| order.get("entity_id").cloned())
                    .ok_or_else(|| Error::Execution(format!("Order '{id}' not found.")))?;
                let entity_id = match entity_id {
                    Value::String(text) => text,
                    other => other.to_string(),
                };
                Ok(vec![self.client.get(
                    &format!("V1/orders/{}", encode_component(&entity_id)),
                    &[],
                )?])
            }
            Err(error) => Err(error.into()),
        }
    }

    fn shipment_get(&mut self, p: &Params) -> Result<Vec<Value>> {
        let id = p.required("id", "Shipment ID or increment ID")?;
        match self
            .client
            .get(&format!("V1/shipment/{}", encode_component(&id)), &[])
        {
            Ok(shipment) if !shipment.is_null() && shipment.get("entity_id").is_some() => {
                Ok(vec![shipment])
            }
            Ok(_) => self.shipment_by_increment(&id),
            Err(error) if is_client_error(&error) => self.shipment_by_increment(&id),
            Err(error) => Err(error.into()),
        }
    }

    fn shipment_by_increment(&mut self, id: &str) -> Result<Vec<Value>> {
        crate::telemetry::fallback();
        let mut criteria = Criteria::default();
        criteria.add_filter("increment_id", id, "eq");
        let found = items_of(self.client.get("V1/shipments", &criteria.to_params())?);
        let first = found
            .into_iter()
            .next()
            .ok_or_else(|| Error::Execution(format!("Shipment '{id}' not found.")))?;
        Ok(vec![first])
    }

    fn company_credit(&mut self, p: &Params, increase: bool) -> Result<Vec<Value>> {
        let id = p.required("id", "Credit ID")?;
        let amount_text = p.required("amount", "Amount")?;
        let amount: f64 = amount_text
            .parse()
            .ok()
            .filter(|value: &f64| value.is_finite() && *value > 0.0)
            .ok_or_else(|| Error::Config("amount must be a positive number".into()))?;
        let operation_type = match p.text("creditOperationType")? {
            Some(value) => value
                .parse::<u8>()
                .ok()
                .filter(|value| (1..=6).contains(value))
                .ok_or_else(|| {
                    Error::Config("creditOperationType must be between 1 and 6".into())
                })?,
            None if increase => 1,
            None => 3,
        };
        let currency = match p.text("currency")? {
            Some(currency) => currency,
            None => self
                .client
                .get(&format!("V1/companyCredits/{}", encode_component(&id)), &[])?
                .get("currency_code")
                .and_then(Value::as_str)
                .unwrap_or("USD")
                .to_owned(),
        };
        let mut body = json!({
            "value": amount,
            "currency": currency,
            "operationType": operation_type,
            "options": {
                "purchase_order": p.text("purchaseOrder")?.unwrap_or_default(),
                "order_increment": "",
                "currency_display": currency,
                "currency_base": currency,
            }
        });
        if let Some(comment) = p.text("comment")? {
            body["comment"] = Value::String(comment);
        }
        let verb = if increase {
            "increaseBalance"
        } else {
            "decreaseBalance"
        };
        let result = self.client.post(
            &format!("V1/companyCredits/{}/{verb}", encode_component(&id)),
            &body,
        )?;
        let mut output = action("creditId", &id, result);
        output[0]["amount"] = json!(amount);
        output[0]["currency"] = Value::String(currency);
        Ok(output)
    }

    fn import_settings(&self, p: &Params) -> Result<Map<String, Value>> {
        let mut source = Map::new();
        source.insert(
            "entity".into(),
            Value::String(
                p.text("entityType")?
                    .unwrap_or_else(|| "catalog_product".into()),
            ),
        );
        source.insert(
            "behavior".into(),
            Value::String(p.select(
                "behavior",
                &["append", "replace", "delete_entity"],
                "append",
            )?),
        );
        source.insert(
            "validation_strategy".into(),
            Value::String(p.select(
                "validationStrategy",
                &["validation-stop-on-errors", "validation-skip-errors"],
                "validation-stop-on-errors",
            )?),
        );
        source.insert(
            "allowed_error_count".into(),
            json!(p.uint("allowedErrorCount", 10, 0, 1_000_000)?),
        );
        Ok(source)
    }

    fn import_json(&mut self, p: &Params, all_items: &[Value]) -> Result<Vec<Value>> {
        let mut source = self.import_settings(p)?;
        let items = match p
            .select("importSource", &["items", "data"], "items")?
            .as_str()
        {
            "items" => all_items.to_vec(),
            _ => match p.json("data")? {
                Some(Value::Array(list)) => list,
                Some(value @ Value::Object(_)) => vec![value],
                Some(_) => return Err(Error::Config("data must be a JSON object or array".into())),
                None => {
                    return Err(Error::Config(
                        "data is required when importSource is 'data'".into(),
                    ));
                }
            },
        };
        if items.is_empty() {
            return Err(Error::Execution("nothing to import: no rows".into()));
        }
        let count = items.len();
        source.insert("items".into(), Value::Array(items));
        let result = self
            .client
            .post("V1/import/json", &json!({ "source": source }))
            .map_err(|e| not_found_hint(e, "V1/import/json", "ensure the instance provides the Import API (Magento Open Source / Adobe Commerce 2.4.7 or later)"))?;
        let mut output = emit(result, OutputMode::Raw, "result");
        output[0]["rows"] = json!(count);
        Ok(output)
    }

    fn import_csv(&mut self, p: &Params) -> Result<Vec<Value>> {
        let mut source = self.import_settings(p)?;
        let csv = p
            .text_raw("csvData")?
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| Error::Config("csvData is required for import.csv".into()))?;
        source.insert("csv_data".into(), Value::String(base64(csv.as_bytes())));
        for (setting, key) in [
            ("fieldSeparator", "import_field_separator"),
            ("multiValueSeparator", "import_multiple_value_separator"),
            (
                "emptyValueConstant",
                "import_empty_attribute_value_constant",
            ),
            ("imagesFileDir", "import_images_file_dir"),
        ] {
            if let Some(value) = p.text_raw(setting)? {
                source.insert(key.into(), Value::String(value));
            }
        }
        let result = self
            .client
            .post("V1/import/csv", &json!({ "source": source }))
            .map_err(|e| not_found_hint(e, "V1/import/csv", "ensure the instance provides the Import API (Magento Open Source / Adobe Commerce 2.4.7 or later)"))?;
        Ok(emit(result, OutputMode::Raw, "result"))
    }
}

pub fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Runs the configured operation for every input item.
pub fn execute<T: Transport>(
    config: &Map<String, Value>,
    items: &[Value],
    transport: &mut T,
) -> Result<Vec<Value>> {
    let mut output = Vec::new();
    execute_with(config, items, transport, |_, row| output.push(row))?;
    Ok(output)
}

/// Split responses keep the originating input. A whole-input import or an
/// invocation without items has no single source row.
pub fn execute_with<T: Transport>(
    config: &Map<String, Value>,
    items: &[Value],
    transport: &mut T,
    mut emit: impl FnMut(Option<u32>, Value),
) -> Result<()> {
    let settings = Settings::parse(config)?;
    let empty = Value::Object(Map::new());
    let batch = settings.operation.value == "import.json"
        && config
            .get("importSource")
            .and_then(Value::as_str)
            .unwrap_or("items")
            == "items";
    crate::telemetry::operation(settings.platform, batch, settings.execute_once);
    let targets: Vec<&Value> = if items.is_empty() || settings.execute_once || batch {
        vec![items.first().unwrap_or(&empty)]
    } else {
        items.iter().collect()
    };
    let mut rest_budget = RestBudget::default();
    for (index, item) in targets.into_iter().enumerate() {
        let _span = crate::telemetry::item();
        let params = Params::new(config, item, index, settings.operation);
        let scope = params.text("scopeCode")?;
        if scope.is_none()
            && params
                .raw("scopeCode")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
        {
            return Err(Error::Config(
                "Store scope resolved to an empty code".into(),
            ));
        }
        if scope.is_some() && matches!(settings.platform, Platform::Saas) {
            return Err(Error::Config(
                "Store scope override requires a PaaS connection".into(),
            ));
        }
        let code = match scope.as_deref() {
            None => settings.store_code.as_deref(),
            Some("/") => None,
            other => other,
        };
        let mut client = Client::new(&settings.base_url, settings.platform, code, transport)
            .map_err(Error::Config)?;
        let mut runner = Runner {
            client: &mut client,
            rest_budget: &mut rest_budget,
        };
        let origin = (!batch && !items.is_empty()).then_some(index as u32);
        for row in runner.run(&params, items)? {
            emit(origin, row);
        }
    }
    Ok(())
}
