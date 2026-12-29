"""Verify the built component and a temporary bundle against the Wormation host CLI.

`wormation-server plugin test` runs without HTTP grants, so these checks cover
descriptor/form validation, configuration errors and per-item placeholders up
to the (denied) HTTP call. The HTTP behaviour of every operation is covered by
`cargo test` with an in-memory Magento mock.
"""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

cli = [os.getenv("WORMATION_SERVER", "wormation-server"), "plugin"]
component = Path("plugin.wasm")
print("SHA256", hashlib.sha256(component.read_bytes()).hexdigest())

DENIED = "Magento API request failed: plugin HTTP target is not allowed"

with tempfile.TemporaryDirectory() as tmp:
    tmp_path = Path(tmp)
    bundle = tmp_path / "test.wormation-plugin"
    subprocess.run(
        [*cli, "pack", "--manifest", "manifest.toml",
         "--component", component, "--output", bundle],
        check=True,
    )
    manifest = json.loads(bundle.read_text())["manifest"]
    source = tomllib.loads(Path("manifest.toml").read_text())
    assert manifest["protocol"] == "0.3.0"
    example = json.loads(Path("smoke.json").read_text())
    start, products, summary = example["nodes"]
    assert start["type"] == "trigger.start" and summary["type"] == "core.set"
    assert all("credential" not in json.loads(node["configJson"]) for node in example["nodes"])
    assert json.loads(products["configJson"])["operation"] == "product.list"
    prefix = f"tenantpkg.{manifest['id']}.adobecommerce.product@{manifest['version']}:"
    assert products["type"].startswith(prefix), "Update the smoke.json version"
    if os.getenv("GITHUB_REF_TYPE") == "tag":
        assert products["type"] == prefix + hashlib.sha256(component.read_bytes()).hexdigest(), (
            "Pin smoke.json to the release component before tagging"
        )
    policy = manifest["execution"]["adobecommerce.api"]
    assert policy["automatic_retry"] is False
    assert set(policy["requires"]) == {"http", "dependent-choices"}
    assert not manifest.get("requires_provider") and not manifest.get("credential_provider")
    assert manifest["hosts_from_credentials"] and manifest["hosts"] == ["ims-na1.adobelogin.com"]
    assert len(manifest["kinds"]) == 25
    grants = [(kind, name) for kind, settings in manifest["execution"].items()
              for name in settings["requires"] if name.startswith("choices:")]
    assert len(grants) == len(set(grants)) == 120
    assert all(not settings["automatic_retry"] for settings in manifest["execution"].values())
    assert ("adobecommerce.product", "choices:paas_sku_products") in grants
    assert ("adobecommerce.product", "choices:saas_sku_products") in grants
    shutil.copytree("icons", tmp_path / "icons")
    invalid = tmp_path / "missing-grant.toml"
    invalid.write_text(Path("manifest.toml").read_text().replace(', "choices:paas_sku_products"', '', 1))
    rejected = subprocess.run([*cli, "pack", "--manifest", invalid, "--component", component,
                               "--output", tmp_path / "invalid.wormation-plugin"], capture_output=True, text=True)
    assert rejected.returncode and "execution policies" in rejected.stderr, rejected.stderr
    assert sorted(source["kinds"]) == manifest["kinds"]
    assert manifest["credential_bindings"] == [
        {"type": name, "kinds": source["kinds"], "required": True}
        for name in ("paas", "oauth1", "saas")
    ]
    assert manifest["credential_types"] == source["credential_types"]
    paas, oauth1, saas = manifest["credential_types"]
    assert paas["id"] == "paas" and paas["auth"] == {"kind": "bearer", "token": "token"}
    assert oauth1["id"] == "oauth1" and oauth1["auth"] == {
        "kind": "oauth1", "consumer_key": "consumer_key", "consumer_secret": "consumer_secret",
        "token": "access_token", "token_secret": "token_secret", "signature_method": "signature_method",
    }
    # Both shop connections share one declaration and one approval per lookup.
    forms = component.read_bytes()
    assert b'"connection":["paas","oauth1"]' in forms and b'"connection":"paas"' not in forms
    assert saas["id"] == "saas" and saas["auth"]["kind"] == "oauth2_client_credentials"
    assert saas["auth"]["token_url"] == "https://ims-na1.adobelogin.com/ims/token/v3"
    for contract, secrets in [
        (paas, ["token"]),
        (oauth1, ["consumer_secret", "access_token", "token_secret"]),
        (saas, ["client_secret"]),
    ]:
        assert contract["expose"] is True
        assert [f["name"] for f in contract["fields"] if f.get("secret")] == secrets
        assert {f["name"]: f["default"] for f in contract["fields"] if "default" in f} == (
            {"signature_method": "HMAC-SHA256"} if contract is oauth1 else {}
        )
    assert manifest["icon"] == "plugin:commerce" and "<svg" in manifest["icons"]["commerce"], manifest

    def write_json(name, value):
        path = tmp_path / name
        path.write_text(json.dumps(value))
        return path

    # The raw component sees `credential` as given: it stands in for the
    # connection data Wormation passes for a selected credential.
    shop = {"origin": "https://shop.example.com", "fields": {"platform": "paas"}}
    base = {"credential": shop}
    states = write_json("states.json", {**base, "resource": "order", "operation": "orderState.list"})
    output = subprocess.check_output([*cli, "test", bundle, "--kind", "adobecommerce.order", "--items", "items.json", "--config", states])
    expected = ["new", "pending_payment", "processing", "complete", "closed", "canceled", "holded", "payment_review"]
    assert json.loads(output) == {"main": [{"state": state} for state in expected] * 2}
    removed_actions = {
        "invoice": ("void",),
        "creditMemo": ("cancel",),
        **{resource: ("update", "delete") for resource in ("website", "storeGroup", "storeView")},
    }
    for resource, actions in removed_actions.items():
        for action in actions:
            removed = write_json(f"removed-{resource}-{action}.json", {
                **base, "resource": resource, "operation": f"{resource}.{action}",
                "id": "7", "confirm": True, "data": '{"name":"Renamed"}',
            })
            for kind in ("adobecommerce.api", f"adobecommerce.{resource.lower()}"):
                proc = subprocess.run(
                    [*cli, "test", bundle, "--kind", kind, "--items", "items.json", "--config", removed],
                    capture_output=True, text=True,
                )
                assert proc.returncode and "choose a valid operation for resource" in proc.stderr, proc.stderr
    cases = [
        # (artifact, items, config, expected stderr fragment)
        (component, "items.json", "config.json", DENIED),
        (component, "items.json", write_json("category.json", {**base, "resource": "category", "operation": "category.assignProduct", "scopeCode": "de", "id": "8", "sku": "{sku}"}), DENIED),
        (component, "items.json", write_json("hierarchy.json", {**base, "resource": "store", "operation": "store.hierarchy", "includeConfig": True}), DENIED),
        (component, "items.json", write_json("invoice.json", {**base, "resource": "invoice", "operation": "invoice.create", "id": "10"}), DENIED),
        (component, "items.json", write_json("refund.json", {**base, "resource": "invoice", "operation": "invoice.refund", "id": "10"}), "Confirm financial action"),
        (bundle, "items.json", write_json("wrong_resource.json", {**base, "resource": "order", "operation": "invoice.capture", "id": "10", "confirm": True}), "choose a valid operation for resource"),
        (component, "items.json", write_json("status.json", {**base, "resource": "order", "operation": "order.setStatus", "id": "10"}), "Status is required"),
        (component, "items.json", write_json("saas.json", {"credential": {"origin": "https://na1.api.commerce.adobe.com", "fields": {"platform": "saas", "tenant_id": "T1"}}, "resource": "order", "operation": "order.list", "filters": "status=pending"}), DENIED),
        (component, "items.json", write_json("rest.json", {**base, "resource": "rest", "operation": "rest.request", "method": "POST", "path": "V1/products/{sku}/media", "data": "{\"entry\": {}}"}), DENIED),
        (bundle, "items.json", write_json("bad_rest_mode.json", {**base, "resource": "rest", "operation": "rest.request", "method": "POST", "path": "V1/orders", "restOutputMode": "table"}), "restOutputMode must be one of: direct, split, raw"),
        (bundle, "items.json", write_json("bad_list_mode.json", {**base, "resource": "order", "operation": "order.list", "outputMode": "direct"}), "outputMode must be one of: split, raw"),
        (component, "items.json", write_json("defaults.json", base), DENIED),
        # Offline `plugin test` runs the bundle like the raw component (no saved
        # credentials or bindings), so the config's connection is used as given.
        (bundle, "items.json", "config.json", DENIED),
        (component, "items.json", write_json("no_connection.json", {"operation": "product.list"}), "select an Adobe Commerce connection"),
        (component, "items.json", write_json("bad_url.json", {"credential": {"origin": "shop.example.com", "fields": {}}}), "Service URL must start with https://"),
        (component, "items.json", write_json("saas_tenant.json", {"credential": {"origin": "https://x.example", "fields": {"platform": "saas"}}}), "use the full REST endpoint"),
        (component, "items.json", write_json("bad_op.json", {**base, "resource": "order", "operation": "order.explode"}), "choose a valid operation for resource"),
        (component, "items.json", write_json("cleared_op.json", {**base, "resource": "product", "operation": None}), "choose a valid operation for resource"),
        (component, "items.json", write_json("dynamic_op.json", {**base, "$expressions": {"operation": "{{ $json.action }}"}}), "choose a valid operation for resource"),
        (component, "items.json", write_json("bad_filter.json", {**base, "resource": "order", "operation": "order.list", "filters": "status"}), "invalid filter"),
        (component, "items.json", write_json("bad_json.json", {**base, "resource": "customer", "operation": "customer.create", "data": "{nope"}), "data must be valid JSON"),
        (component, "items.json", write_json("missing_sku.json", {**base, "operation": "product.get"}), "SKU is required for product.get"),
        (component, "items.json", write_json("missing_field.json", {**base, "operation": "product.get", "sku": "{product_sku}"}), "placeholder {product_sku} not found in input item 0"),
    ]

    def run(case):
        artifact, items_file, config_file, expected = case
        proc = subprocess.run(
            [*cli, "test", artifact, "--kind", "adobecommerce.api", "--items", items_file, "--config", config_file],
            capture_output=True,
            text=True,
        )
        assert proc.returncode != 0 and expected in proc.stderr, (artifact, config_file, proc)

    with ThreadPoolExecutor(max_workers=min(4, os.cpu_count() or 2)) as pool:
        for future in [pool.submit(run, case) for case in cases]:
            future.result()

    if os.getenv("GITHUB_REF_TYPE") == "tag":
        version = manifest["version"]
        if os.environ["GITHUB_REF_NAME"] != f"v{version}" or version != tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]:
            raise SystemExit("Tag, manifest and crate versions must match")
        Path(f"adobe-commerce-{version}.wormation-plugin").write_bytes(bundle.read_bytes())

print("All plugin checks passed.")
