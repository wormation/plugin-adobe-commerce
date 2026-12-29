# Adobe Commerce plugin for Wormation (Rust)

A [Wormation](https://docs.wormation.com/) WebAssembly node for the REST API of
**Magento Open Source**, **Mage-OS** and **Adobe Commerce** (on-premises, Cloud
PaaS and Adobe Commerce as a Cloud Service / SaaS).

It extends the REST features of
[mage-remote-run](https://github.com/muench-dev/mage-remote-run). Add a node for
one of 24 resources, such as **Adobe Commerce: Products** or **Adobe Commerce:
Orders**. Choose an **Operation**. The original `adobecommerce.api` node
remains available as **All operations (legacy)** for existing configurations.

The package includes all three connection types. Version 4.1 requires a Wormation
release **0.78.0 or later** on the server and all workers with plugin protocol
**0.3.0** active.

### Choose values from the shop

Save the flow and select a connection. Under **Products → Get by SKU**, click
**Look up SKU**. Search the current page by name or SKU, or choose **Next page**
for another 25 products. The node saves the SKU. For orders, invoices, shipments
and credit memos choose the identifier mode first. **Increment ID** preserves
leading zeroes. Creating a shipment or invoice selects an order.

For PaaS, use the shop base URL without `/rest`. Blank scope inherits the
connection, `/` removes scope, and `all` selects all views. SaaS uses the
instance URL and requires blank scope. Recheck IDs after changing settings.
Use manual values or mappings for unsupported sources (including address,
tracking and credit profile IDs), or when a service lacks the route.
If **Look up** fails, check the exact field GET under **Manage capabilities**,
the connection permissions and the store. Only approve the routes needed.
Manual input works with lookup grants disabled. The legacy node keeps its
original manual fields.

Adobe, the Adobe logo, Adobe Commerce and Magento are trademarks of Adobe.
This plugin is not affiliated with or endorsed by Adobe.

## OpenTelemetry

On a Wormation worker with node telemetry support, the host creates a
`plugin.operation` span for `adobecommerce.api` and a client span per REST
send. Search for `wormation.plugin.operation=order.get`. A lookup by increment
ID can include a failed first request, a search and a successful fetch.
Check the **operation** outcome before treating an HTTP error as a failed node.

Set `OTEL_EXPORTER_OTLP_ENDPOINT` on the server and workers. To continue a trace
in an instrumented Magento backend, add its exact origin (for example
`https://shop.example.com`) to `WORMATION_TRACE_ORIGINS` on the worker.
The host sends `traceparent` after destination and credential checks. No
collector permissions or tokens are required in this package.

The guest reports platform, batch/run-once mode, item boundaries and fallbacks
using fixed trace events. Set `WORMATION_PLUGIN_ITEM_SPANS=true` for per-item
spans. Neither custom request paths nor input values are used as operation names.
Older hosts treat the events as trace logs. Worker Prometheus metrics include
`wormation_plugin_operation_duration_seconds` and `wormation_plugin_work_total`.

## Operations

| Area | Operations |
|---|---|
| REST | Custom request (any method/path, query parameters, JSON body, optional filters/sort) |
| Connection | Test (`GET V1/store/storeViews`) |
| Modules | List |
| Websites, store groups, store views | List, get, exact code lookup, search, hierarchy, default group/view, active views, assigned groups/views, root category |
| Store configs and directory | List, get config by view ID, resolve store context, locales and time zones in use, countries, regions, currency rates |
| Customers | List, search by email, get, create, update, delete, resend confirmation email |
| Customer groups | List, get |
| Orders | List, latest, search, get, create/save entity, save address, email, get/set status, status history, comments, cancel, hold, unhold, offline refund, list/get items |
| Order reference data | Core states and observed state/status pairs |
| Invoices | List, get, create for order, save, capture, refund, email, list/add comments |
| Credit memos | List, get, save, refund entity, email, list/add comments |
| Payment transactions | List, get |
| Categories | Tree, list, get, create, update, move, delete, list/assign/reposition/remove products, list/get attributes and list options |
| Products | List, get by SKU, list media; product types, attributes (list/get), attribute types, link types |
| Attribute sets | List, get |
| Inventory (MSI) | Stocks (list, get, resolve by sales channel), sources, source selection algorithms |
| Carts | List, get, totals |
| Shipments | List, get by ID or increment ID, create for an order, save, label, add/delete tracking, send email, list/add comments |
| Tax classes | List, get |
| B2B | Companies (list, get, create, update, delete), company roles (list, get), company credit (get, history, increase, decrease), purchase order carts (totals, shipping methods, payment information) |
| Webhooks (SaaS / Adobe Commerce Webhooks) | List, supported list, get by name, subscribe, unsubscribe |
| Adobe I/O Events | Check configuration, supported events, event providers (list, get, create, delete) |
| Import | JSON (input items or a JSON field, in one request), CSV |

The interactive features of mage-remote-run (connection profiles, prompts,
tables, REPL, MCP server, CLI plugins) have no counterpart in a workflow node:
connection settings are node settings, authentication is a Wormation
credential, and results are output items.

## Settings

- **Adobe Commerce connection** – the credential picker. The shop URL,
  platform and store code come from the selected connection (see
  *Authentication*), like `connection select` in mage-remote-run.
- **Resource** – select an area, such as **Orders**, **Products** or
  **Inventory (MSI)**. Search runs locally without contacting the shop.
- **Operation** – select an action for that resource. The default is
  **Products → List**. Try **Orders → Get by ID or increment ID**, or
  search `order number` within Orders. Changing resource clears an
  incompatible operation and its financial confirmation. The connection
  stays selected. Only settings for the selected action are shown and read.
- **Run once** – run a single time instead of once per input item.

### Per-item placeholders

Wormation evaluates whole-node expressions (`{{ $json.sku }}`) once per node
run, using the first input item. To process every input item, text and JSON
settings also accept single-brace placeholders that are resolved against the
current item:

| Placeholder | Value |
|---|---|
| `{sku}`, `{customer.email}`, `{items.0.sku}` | a field path of the item |
| `{$json}` | the whole item |
| `{$index}` | the item index |

When a JSON string is exactly one placeholder, the referenced value keeps its
type: `{"qty": "{qty}"}` sends a number when `qty` is a number. A missing field
fails the node with `placeholder {name} not found in input item N`.

### Filters, sorting and paging

Filters use the mage-remote-run syntax, one filter group per line (groups are
AND-ed); `||` separates alternatives inside a group (OR):

```
status=pending || status=processing
grand_total>=100
sku~MH*            # like 'MH%'
entity_id:in=1,2,3
email!             # not null
```

Shorthands: `=`, `!=`, `>`, `>=`, `<`, `<=`, `~` (like, `*` → `%`), `!~`,
`@@` (finset), `?` (null), `!` (not null); or any Magento condition as
`field:condition=value` (`!in` means `nin`).

**Sort** takes `field[:ASC|DESC]` entries separated by commas. **Return all
pages** follows `total_count` up to **Maximum items**; otherwise **Page** and
**Page size** select one page. **Response fields** sets Magento's `fields`
parameter (e.g. `items[sku,name],total_count`). Named searches still emit one
item per result by default (`outputMode: "split"`). Choose `"raw"` for one
parsed result.

### Custom REST output (v2)

For `rest.request`, **Output** defaults to **Direct data**. Access a returned
object with `{{ $json.id }}`. Its fields, including `body`, `status`, `headers`
and nested `items`, stay intact. Only a top-level array produces separate
items, in order, including duplicates.

| Successful response | Direct output on `main` |
|---|---|
| `{"items":[{"id":7}],"total_count":9}` | `[{"items":[{"id":7}],"total_count":9}]` |
| `[{"id":7},2,null,[3],2]` | `[{"id":7},{"value":2},{"value":null},{"value":[3]},{"value":2}]` |
| `[]` | `[]` (no downstream items) |
| `null` or an empty body | `[{}]` |
| `false` | `[{"value":false}]` |
| `""` | `[{"value":""}]` |

Use `restOutputMode` to select `direct`, `split` or `raw` for custom requests:

- `split` also extracts a search page's `items`, discarding page metadata.
  Non-object list entries use `value`; standalone scalars and null use `result`.
- `raw` emits one parsed result. Objects stay intact, arrays use `items`
  (including `{"items":[]}`) and scalars and null use `result`. This mode
  has no HTTP status or header envelope.

Across all inputs, custom requests fail if the output would exceed 100,000
items or 16 MiB of serialized JSON. Host limits still apply. A write may have
succeeded before an output error; check the shop before retrying.

### Stores and categories

`store.hierarchy` joins websites, stores (store groups) and store views by ID.
`layout` accepts `nested` (default), `website`, `group` or `view`. Enable
`includeConfig` to fetch store configurations as well. Admin and inactive views
are excluded by default (`includeAdmin`, `includeInactive`). `store.resolve`
takes a view `code` and returns one context with website, group, root category,
view and available configuration details.

On PaaS, `scopeCode` overrides the connection's store code per input item.
Blank inherits the connection; `/` selects the unscoped REST base, `all`
selects all views where supported. SaaS rejects overrides. A store scope
doesn't automatically filter sales searches: use `storeId` on `order.list`.

For example, connect these two nodes to fetch each active store's category tree:

```json
{"resource":"store","operation":"store.hierarchy","layout":"view","executeOnce":true}
```
```json
{"resource":"category","operation":"category.tree","scopeCode":"{store_code}","rootCategoryId":"{root_category_id}","depth":3}
```

`category.list` uses paged search criteria. For `category.create` and
`category.update`, `data` contains the category fields directly. Updates
take `id` separately. `category.move` takes `id`, `parentId` and optional
`afterId`. `category.products`, `category.assignProduct`, `category.updateProduct`
and `category.removeProduct` take the category `id`; writes take `sku` and
assignment/position updates accept `position` (default 0).

### Sales and financial actions

Document operations use entity IDs by default. `order.get` and `shipment.get`
retain their original fallback. Choose `idType: "entity"` for strict reads
or `"increment"` to search first and require exactly one matching document.
Keep increment IDs as strings to preserve leading zeroes. `invoice.create`
and `shipment.create` identify the **order**. `shipment.deleteTrack` takes a track ID.

```json
{"resource":"order","operation":"order.setStatus","idType":"increment","id":"{order_number}","status":"ready_for_shipping","comment":"Sent to warehouse"}
```

Magento validates the status against the order's current state. `order.comments`
returns all history entries; `order.statusHistory` selects entries with a status
and optionally filters by `since` (inclusive `YYYY-MM-DD HH:MM:SS`). Repeated
statuses can occur. `orderState.list` returns Magento's eight core states.
`orderStatus.list` deduplicates state/status pairs **observed on the selected
order pages**. Core Sales REST doesn't expose a complete configured status catalog.

`order.list` accepts `state`, `status` and `since` (updated at).
Invoice, credit memo and shipment lists accept `since` and `orderId`;
order item and transaction lists also accept `orderId` (entity ID).
Repository create/save operations take the entity fields in `data`, without
the `entity` wrapper. `order.updateAddress` takes the order ID and address
fields, including the address entity ID when updating an existing record.

```json
{"resource":"invoice","operation":"invoice.create","id":"{order_id}","capture":false,"items":[{"order_item_id":"{item_id}","qty":"{qty}"}]}
```

For invoice creation and order/invoice refunds, **blank items means all eligible
items**. Supply a non-empty `items` array for partial operations. `arguments`
accepts the endpoint's JSON creation arguments. `capture` defaults to false.
`invoice.capture` and refunds require
`confirm: true`. `order.refund` is offline. `invoice.refund` and
`creditMemo.refund` default to offline; set `online: true` only for supported
payment methods. The latter takes the credit memo entity in `data`.
The plugin sends each write once per input item. Check for completed writes
before rerunning a failed workflow. Route availability depends on edition,
installed modules and permissions, especially on SaaS.

## Authentication and connections

Shop hosts come from the selected connection. Only SaaS needs the fixed
Adobe IMS host. The node's credential picker offers three connection types, like
mage-remote-run connection profiles:

**Adobe Commerce / Magento / Mage-OS (Access token)** – Magento Open Source, Mage-OS,
Adobe Commerce on-premises and Cloud PaaS (`<url>/rest[/<store>]/V1/…`):

| Field | Meaning |
|---|---|
| **Shop URL** | The shop's base URL, e.g. `https://shop.example.com` or `https://example.com/shop` (no port). |
| **Access token** | An integration access token (requires *Stores → Configuration → Services → OAuth → Consumer Settings → Allow OAuth Access Tokens to be used as standalone Bearer tokens*) or an admin token, sent as Bearer. |
| **Store code** | Optional store scope such as `default` or `all`. |

**Adobe Commerce / Magento / Mage-OS (OAuth 1.0a)** – the same shops and routes, without
allowing access tokens as standalone Bearer tokens:

| Field | Meaning |
|---|---|
| **Shop URL**, **Store code** | As above. |
| **Consumer key**, **Consumer secret**, **Access token**, **Access token secret** | Magento shows all four when you activate the integration under *System → Integrations*. |
| **Signature method** | Keep **HMAC-SHA256**. Choose **HMAC-SHA1** only for Magento 2.4.3 and older if needed. |

The Wormation worker signs each request. The plugin never receives the three
secrets. To change the shop URL or the consumer key, enter all three again.

**Test connection** runs `GET /rest/V1/store/storeViews` for both shop types.

For **Purchase order carts** on Adobe Commerce B2B, use a separate access-token
connection with a short-lived customer token for the buyer. These routes use
Magento's `self` permission. Enter the purchase order's **quote ID** as the cart
ID and the buyer's saved customer address ID for shipping estimates. Verify
access with `purchaseOrderCart.totals`; the store-views connection test can
return 401 for a buyer. An OAuth 1.0a integration cannot replace the buyer's
customer token.

**Adobe Commerce as a Cloud Service (OAuth 2.0)** – SaaS (`<url>/<tenant>/V1/…`):

| Field | Meaning |
|---|---|
| **REST endpoint** | Copied from the instance details in Commerce Cloud Manager, e.g. `https://na1-sandbox.api.commerce.adobe.com/AbCdEf0123456789XyZ` (it ends with the Instance ID). |
| **Client ID**, **Client secret** | OAuth Server-to-Server credentials from the Adobe Developer Console. |

Wormation requests an access token from
`https://ims-na1.adobelogin.com/ims/token/v3` with the client credentials (in the
request body) and the scope
`openid,AdobeID,email,profile,additional_info.roles,additional_info.projectedProductContext,commerce.accs`,
refreshes it before it expires and sends it as Bearer. The administrator
approves `ims-na1.adobelogin.com` together with this type. There is no
connection test for SaaS (the test path cannot contain the Instance ID).

Create one connection per shop. The plugin receives only the connection type,
Service URL and public fields; Wormation keeps tokens and secrets and sends
them only to the connection's Service URL (or the token URL). To move a
connection to another shop, change its URL and enter the secret again.

### Directory plugins and limits

For a **directory plugin** (`WORMATION_PLUGIN_DIR`, all tenants), copy
`plugin.wasm` to the plugin directory of the server and every worker and allow
hosts with `WORMATION_PLUGIN_HTTP_ALLOW=adobecommerce.api=shop.example.com`.
Directory plugins can't use saved credentials.

The host does not follow redirects. Private addresses require an administrator's
tenant network rule. This node allows 2 MiB per HTTP body. Default worker
limits include 16 requests per run, 30 seconds, 128 MiB of guest memory and
32 MiB of output. Several pages or inputs share that budget, including any
extra requests to resolve increment IDs. The custom REST output limits above
apply as well. The worker also limits WebAssembly instructions (fuel). In a
v0.66.0 test with large strings, seven HTTP responses totaling 14 MiB of JSON
output succeeded. Eight totaling 16 MiB exhausted fuel. The exact threshold
depends on the data. Use smaller batches if a run reports `all fuel consumed`.

## Troubleshooting

| Symptom | What to check |
|---|---|
| Connection refused or domain blocked | Check the HTTPS origin, certificate chain, network rules and approved connection type. Use the final URL without a redirect. |
| HTTP 401 or 403 | Check the integration's resource permissions and token validity. A store-views test alone cannot establish access to orders or products. For SaaS, check the instance ID, IMS host approval and Developer Console roles. Try an allowed read. |
| OAuth 1.0a: HTTP 400 or 401 | Check the four values, that the integration is active, the signature method and the clocks of worker and shop. A proxy must not change the scheme, host or path. Current shops answer 400 to HMAC-SHA1. In a **Custom REST** query, number 11 or more filter groups, filters or sort orders from 10: Magento rejects the signature if one- and two-digit indexes are mixed. The **Filters** and **Sort** settings do this for you. |
| HTTP 414 on a long search | The URL exceeds the web server's limit. Split the search into several smaller ones. OAuth 1.0a reaches the limit sooner because signed URLs encode brackets: with Apache's defaults, a test shop accepted 33 filter groups and rejected 36. |
| No match, ambiguous order or HTTP 404 | Check store scope, case-sensitive SKU and ID mode. Preserve leading zeros on increment IDs. Compare the route with the shop's REST schema: B2B, imports, webhooks and events need specific modules or editions. |
| HTTP 429 or 503 | Respect the service's retry interval or wait for recovery. Reduce parallel reads. Check order, shipment or payment state before any manual retry of a write. |
| Large response, request limit or timeout | Request fewer fields; keep `items` and `total_count` for searches. Lower **Page size** for a large page. Lower **Maximum items** or process individual pages in separate runs for a large result. |
| Import exceeds 2 MiB | Split rows before the node. JSON includes wrappers and escaping. PaaS encodes CSV as base64, adding roughly a third plus the JSON envelope. SaaS converts CSV to JSON, repeating the headers for each record. |
| Invoice refund returns HTTP 400 mentioning `isValidDecimalRefundQty` | On Mage-OS 4.2.0 the invoice REST endpoint can reject a quantity even for a full offline refund. Check the order, invoice, credit memos and payment records before taking further action. Escalate the validation error to the shop administrator. |
| Shipment fails without a comment on v3.0.0 | Check for an existing shipment first. Upgrade the draft or provide a comment. A blank comment is omitted starting in v3.1.0. |

## Install

**Upgrading to v4.1.0:** Upgrade the Wormation server and all workers first. An
older worker prevents activation. Approve the new OAuth 1.0a connection type.
Existing access-token and SaaS connections keep working. Remove this version
before rolling Wormation back to 0.77.0 or older.

**Upgrading from v3.1.0 to v4.0.0 (breaking):** Keep v3 enabled for pinned
flows and queued runs. Before upgrading a draft, remove or redesign steps that
use these eight operations. Both the API node and the resource nodes reject
them before making any HTTP request.

- `invoice.void`: On Mage-OS 4.2.0, the payment method received the void
  and REST returned `true`, but the invoice and authorization remained open.
  Pause affected v3 flows and reconcile the provider, invoice and transactions
  before taking further action. Retrying could repeat the financial operation.
- `website.update`, `website.delete`, `storeGroup.update`, `storeGroup.delete`,
  `storeView.update`, `storeView.delete`: standard Commerce REST exposes
  read-only store collections. Use Commerce Admin to change the hierarchy.
  All store reads remain available.
- `creditMemo.cancel`: Mage-OS 4.2.0 and Adobe Commerce 2.4.8-p5 reject
  cancellation even for pending memos. Changing the state with
  `creditMemo.save` does not reverse a refund.

Activate v4 separately, check the selected connection and lookup grants, and
compare a read before publishing. Empty projected searches now yield zero
split items. Single-page raw output still preserves `items: null`.

- Check any saved Adobe I/O provider IDs against `provider_id` before deletion.
  The picker now stores that ID. Reads also accept a legacy `id`. Unsubscribe
  refuses a hook name shared by multiple batches.
- Review company credit operations against [Adobe's transaction types](https://developer.adobe.com/commerce/webapi/rest/b2b/credit-manage).
  Stored values are unchanged. Labels now identify 2 as Update, 4 as Reimburse,
  5 as Refund and 6 as Revert. Verify the balance and history before any retry.
- Review failed CSV runs before enabling a draft. [SaaS supports JSON imports only](https://developer.adobe.com/commerce/webapi/rest/modules/import).
  **Import: CSV** now sends one JSON import on SaaS. Use UTF-8, a unique
  nonempty header per column (up to 4096), one ASCII delimiter, and equal
  widths. Double quotes protect delimiters and line breaks; escape a quote
  with `""`. Cells remain strings. Leave the multi-value separator and empty
  marker at their defaults and the server image directory blank. PaaS still
  sends the original CSV to `V1/import/csv`. Neither path retries a failed write.

**Upgrading from v3.0.0 to v3.1.0:** Upgrade the packer, server, workers and
editor to Wormation 0.67.0+ first. Keep the old version enabled for pinned
flows. Review and activate the new package, select the compatible connection
in a draft and compare a read before publishing. The node uses the same
connection types, operation IDs and output modes. Review the additional
optional lookup grants for each resource node. Shipment
creation omits blank comments. Requests over 2 MiB fail before sending.
Restore the old revision to roll back. Never replay a payment or shipment
just to test an upgrade.

**Upgrading to v3.0.0 (breaking):** Update the packer, server, workers and
editor to Wormation 0.53.0+ and verify protocol 0.3.0 is active under
**Workers → Update protocol**. Keep the previous package enabled for pinned
flows and runs. Activate v3 separately and upgrade a draft.

- Set **Resource** and **Operation** together. Operation IDs and output modes
  are unchanged. Older configurations without `resource` default to Products;
  for example, add `"resource":"order"` to an `order.list` node.
  Use the editor to select the matching resource for grouped operations such
  as **Orders → List items** (`orderItem.list`).
- Both selectors require fixed values. Replace any expression on `operation`
  with branches leading to the corresponding fixed actions. Other input
  expressions and per-item placeholders still work.
- Check that the connection comes first in display and Tab order in both
  inspectors. Switch resources, verify the connection stays selected and
  reselect the action. Review financial confirmations without running writes.
  Automatic retries are disabled for the node. Check the shop before manually
  retrying a write whose result is unknown.

**Upgrading to v2.0.0 (breaking):** Only custom requests change their default
output. Keep the old version, connections and grants enabled for pinned flows
and queued runs. Approve and enable v2 separately, then upgrade a draft. Reuse
compatible credentials under **Manage capabilities**. A saved `outputMode`
of `split` or `raw` still works when `restOutputMode` is absent. Set the
custom **Output** explicitly in the draft; it takes precedence over the list
setting, which the editor can retain when switching operations.

With direct data, change `{{ $json.result }}` to `{{ $json.value }}` for
scalars. A custom search now passes one page to the next node; read
`{{ $json.total_count }}` or select `split` to keep running once per match.
Reopen the draft and verify mappings and downstream action counts, including
empty results, before publishing. To roll back, restore the previous flow
revision without replaying writes.

**Upgrading from v0.7.0 to v1.0.0:** The node kind, credential types and host
grants are unchanged. Activate the new version and verify a draft before publishing.
Keep earlier versions enabled for pinned workflows and active runs.

1. Install **adobe-commerce** from the Marketplace or upload the single
   `.wormation-plugin` file under **Admin settings → Plugins → Upload package**.
2. In **Manage capabilities**, approve the connection types you need and,
   for SaaS, `ims-na1.adobelogin.com`. Enable the plugin.
3. Under **Credentials**, create an Adobe Commerce connection.
4. Add **Adobe Commerce** to a draft, select the connection and run **Connection and modules → Test**.

**Upgrading from v0.6.x:** Connections owned by `adobe-commerce-credentials`
stay with that provider. Create new connections in **Adobe Commerce** using
the same endpoints and secrets. Keep the provider installed while any consumers
depend on it. For older standalone versions, check **Manage capabilities →
Reuse existing credentials** for compatible connections. Replace pinned nodes
in a draft and test before publishing. Keep previous versions enabled while
published flows or active runs depend on them.

## Examples

### Products by price

With the matching package enabled, use **Flows → Import JSON** to open
[`smoke.json`](smoke.json) as an inactive draft. Select a saved shop connection
with catalog read access in **List demo products**, then save and run. The file
contains no credential, so the editor may show **Unavailable credential** until
you select one. Use demo products with SKUs `DEMO-01` through `DEMO-12`,
names `Demo product 1` through `Demo product 12` and prices 19 down to 8.
The example reads three pages of five, five and two rows. The last step keeps
SKU, name and numeric price, starting with `DEMO-12` at 8. An empty result
means no SKU matched `sku~DEMO-*`; change the filter for your test shop.

### Node settings

Get every product named in the input items:

```json
{"resource": "product", "operation": "product.get", "sku": "{sku}"}
```

Pending orders of the last day, all pages:

```json
{"resource": "order", "operation": "order.list", "status": "pending", "dateFrom": "2026-12-14 00:00:00", "returnAll": true}
```

Add tracking to the shipments in the input items:

```json
{"resource": "shipment", "operation": "shipment.addTrack", "id": "{shipment_id}", "carrierCode": "dhl", "trackNumber": "{tracking}"}
```

Import the input items as products (one request):

```json
{"resource": "import", "operation": "import.json", "importSource": "items", "entityType": "catalog_product", "behavior": "append"}
```

Custom search returning one page, including its count:

```json
{"resource":"rest","operation":"rest.request","path":"V1/orders","filters":"status=pending","restOutputMode":"direct"}
```

Custom endpoint with the previous scalar mapping:

```json
{"resource": "rest", "operation": "rest.request", "method": "PUT", "path": "V1/products/{sku}", "data": "{\"product\": {\"price\": \"{price}\"}}", "restOutputMode":"split"}
```

## Invoice payment fixture

[Wormation_TestHelper](fixtures/magento/README.md) provides a local test
payment method and repeatable checks for `invoice.capture`
on the disposable Mage-OS bench. It uses no gateway account or real funds.
The Magento module stays in this checkout and is excluded from the plugin bundle.

## Shared credentials and order-sync fixture

For legacy shared-account tests only, build the provider, a provider-based
Commerce node and an independent order-sync node using the manifests in
`fixtures/`. These bundles are separate from the single-package release.

```sh
cargo test --locked --workspace
WORMATION_SERVER=/absolute/path/to/wormation-server sh fixtures/build-shared.sh
```

For signed installations append `--signing-key /path/to/seed` once to sign
all three bundles. Install the files in `target/shared/` in this order:

1. `adobe-commerce-credentials.wormation-plugin` is data only. It defines
   `paas` (access token) and `saas` (Adobe IMS OAuth).
   Under **Manage credential types**, approve the types and IMS
   host, then create a provider-owned account under **Credentials**.
2. `adobe-commerce.wormation-plugin` is the current Commerce guest under a
   test-only shared-provider version (0.9.0).
   Approve the required types and the IMS host for OAuth, select the account
   under **Reuse existing credentials** and enable it.
3. `order-sync.wormation-plugin` is an independent read-only fixture. In
   **Manage capabilities**, approve its types and destinations separately.
   Under **Reuse existing credentials** select the saved connection and
   confirm the unsigned package if applicable. Run **Commerce order sync**
   to read the ten most recently updated order statuses.

Revoking the fixture's link leaves Commerce access intact. The two manifests
pin the provider contract digest printed by the packer. When changing the
contract, version the provider and both consumers, and update both pins.
Standalone credentials are not automatically migrated to this contract.

To check standalone and shared credentials without a shop, use the local
debug server, the loopback worker built by
`crates/plugin-host/fixtures/mock_worker.py` in the core checkout, its
Admin UI `buf` installation and Docker (disposable Postgres 18). From this
plugin checkout:

```sh
export WORMATION_SERVER="$PWD/../../wormation/target/debug/wormation-server"
just package
sh fixtures/build-shared.sh
python3 -B fixtures/verify.py
```

Optionally pass a separate v1.0.1 standalone bundle as the argument to
`verify.py` to check the previous output and restore a published revision
after a draft upgrade. For the shared account browser test, run from the
Wormation checkout after building the unsigned fixtures:

```sh
E2E_PROVIDER_BUNDLES="$PWD/../_plugins/plugin-adobe-commerce/target/shared" just test-e2e credential-providers
```

## Build and test

Prerequisites: Rust 1.99 with `rustup target add wasm32-unknown-unknown`,
`cargo install wasm-tools --version 1.264.0 --locked`, Python 3.11+, and
`wormation-server` on `PATH` (or `WORMATION_SERVER=/abs/path/to/wormation-server`).
Both guests use [Wormation Plugin SDK 0.13.0](https://crates.io/crates/wormation-plugin-sdk/0.13.0).
Commerce uses `guest-v3` and `forms` with WIT `wormation:node@0.3.0`.
The independent order-sync fixture stays on `guest` and `wormation:node@0.2.0`.
The native schema test validates the full operation catalogue before packing.
Use `wormation-server` v0.78.0 or later for packaging and checks.
Before tagging, update the node type in `smoke.json` with the release version
and SHA-256 of `plugin.wasm` built with the CI toolchain. The tag check verifies
the pin. A different component build requires its own pin for a local import.

With [just](https://just.systems/) installed, run `just package` to build
`plugin.wasm` and create `adobe-commerce.wormation-plugin` in the repository
root. Rebuilding replaces the bundle only after packing succeeds. The recipes
use `WORMATION_SERVER`, then `wormation-server` on `PATH`, then
`../wormation/target/debug/wormation-server`. Run `just` to list recipes.

Without `just`, run `sh build.sh` followed by
`wormation-server plugin pack --manifest manifest.toml --component plugin.wasm --output adobe-commerce.wormation-plugin`
using a fresh output filename.

```sh
cargo test --locked --workspace  # Commerce and order-sync with mock HTTP
sh build.sh                      # plugin.wasm
python3 check.py                 # forms, config errors, placeholders, denied HTTP
```

`wormation-server plugin test` has no HTTP grants, so `check.py` stops at the
(denied) HTTP call; the requests and outputs of every operation are verified by
`tests/operations.rs`.

## Source layout

| File | Purpose |
|---|---|
| `src/lib.rs` | Wormation guest exports and the host HTTP transport |
| `src/schema.rs` | Editor form, derived from the operation catalog |
| `build.rs` | Pre-rendered descriptors and matching execution requirements |
| `src/pickers.rs` | Lookup routes, projections and ID modes |
| `src/ops/catalog.rs` | Operation IDs, resources and parameters |
| `src/ops.rs` | Dispatch and operation implementations |
| `src/ops/` | Category, sales and store handlers |
| `src/client.rs` | REST client, URL building, Magento error messages |
| `src/search.rs` | `searchCriteria` filters, sorting, paging, local filtering |
| `src/template.rs` | Per-item placeholders |
| `tests/operations.rs` | Request/response tests for every operation |
