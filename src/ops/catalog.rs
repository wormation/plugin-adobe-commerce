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

    pub(crate) fn document(&self) -> Option<&'static str> {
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
