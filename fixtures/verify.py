"""Exercise the packed guests with the disposable server and loopback worker."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
from urllib.parse import parse_qsl, urlsplit

CORE = Path(__file__).resolve().parents[3] / "wormation"
sys.path.insert(0, str(CORE / "crates/plugin-host/fixtures"))
import consent
import integration

SHARED = Path("target/shared")
SHOP = "https://shop.example.com"
IMS = "https://ims-na1.adobelogin.com"
TOKENS = {"paas": "fixture-paas-294", "saas": "fixture-saas-294"}
SECRET = "fixture-client-secret-294"
ORDERS = [{"entity_id": 7}, {"entity_id": 8}]
PAGE = {"items": ORDERS, "total_count": 2}
calls = []


def respond(method, path, headers, body):
    origin = headers["x-fixture-origin"]
    if origin == IMS:
        assert method == "POST" and path == "/ims/token/v3"
        form = dict(parse_qsl(body.decode()))
        assert form["grant_type"] == "client_credentials" and form["client_id"] == "fixture"
        assert form["client_secret"] == SECRET and "commerce.accs" in form["scope"]
        return 200, dict(access_token=TOKENS["saas"], token_type="Bearer", expires_in=3600)
    assert origin == SHOP and method == "GET" and not body
    path = urlsplit(path).path
    platform = "saas" if path.startswith("/tenant/") else "paas"
    assert headers["authorization"] == "Bearer " + TOKENS[platform]
    calls.append(path)
    if path == "/rest/V1/store/storeViews":
        return 200, [{"id": 1}]
    prefix = "/tenant/" if platform == "saas" else "/rest/de/"
    assert path.startswith(prefix)
    return 200, {"V1/orders": PAGE, "V1/empty": [], "V1/mixed": [1, None, [2], 1],
                 "V1/flag": False, "V1/null": None, "V1/blank": b""}[path.removeprefix(prefix)]


def install(call, bundle, component=None, accounts=()):
    plugin = integration.install(call, bundle)
    if component:
        assert plugin["digest"] == hashlib.sha256(component.read_bytes()).hexdigest()
    changes = []
    if accounts:
        candidates = call("PluginService/ListPluginCredentials", package=plugin["package"],
                          version=plugin["version"])["candidates"]
        for account in accounts:
            row, = [c for c in candidates if c["id"] == account]
            assert row["sourcePackage"] == "adobe-commerce-credentials" and not row.get("reason")
            changes.append(dict(id=account, targetType=row["targetType"], revision=row["revision"], grant=True))
    types = [r["id"] for r in plugin["credentialRequests"]]
    assert len(types) == 2
    consent.activate(call, plugin, types, enabled=not plugin.get("credentialProvider"), changes=changes)
    return plugin


def credentials(call, plugin):
    accounts = {}
    for request in plugin["credentialRequests"]:
        if request["strategy"] == "Bearer":
            platform = "paas"
            fields = dict(origin=SHOP, token=TOKENS[platform], store_code="de")
        else:
            platform = "saas"
            fields = dict(origin=SHOP + "/tenant", client_id="fixture", client_secret=SECRET)
        account = call("CredentialService/CreateCredential", name=plugin["package"] + platform + plugin["version"],
                       type=request["id"], fields=fields)["credential"]
        accounts[platform] = account["id"]
    job = call("CredentialService/TestCredential", id=accounts["paas"])
    events = call("CredentialService/WatchCredentialJob", jobId=job["jobId"])
    assert events[-1]["job"]["status"] == "succeeded"
    assert TOKENS["paas"] not in json.dumps(events)
    return accounts


def check(call, plugin, accounts, expected, **settings):
    for platform, credential in accounts.items():
        calls.clear()
        result = integration.run(call, plugin["kinds"][0], dict(credential=credential, **settings), [{}])
        assert result["status"] == "succeeded", result
        assert json.loads(result["itemsJson"]) == expected
        prefix = "/rest/de/" if platform == "paas" else "/tenant/"
        assert calls == [prefix + "V1/orders"], calls
    print(plugin["package"], plugin["version"], "PaaS and SaaS passed")


def drafts(call, candidate, previous):
    flow = call("FlowService/CreateFlow", name="Commerce output")["flow"]
    start, = flow["nodes"]
    flow["edges"] = [{"from": start["id"], "to": "shop"}, {"from": "shop", "to": "map"}]

    def save(target, mode, expression, expected, path="V1/orders"):
        plugin, credential = target
        config = dict(operation="rest.request", credential=credential, path=path, **mode)
        if target == candidate:
            config["resource"] = "rest"
        mapping = dict(keepOnlySet=True, assignments=[dict(name="n", value=expression)])
        flow["nodes"] = [start, dict(id="shop", type=plugin["kinds"][0], configJson=json.dumps(config)),
                         dict(id="map", type="core.set", configJson=json.dumps(mapping))]
        saved = call("FlowService/SaveFlow", flow=flow, expectedDraftVersion=flow["draftVersion"])["flow"]
        flow.update(call("FlowService/GetFlow", id=flow["id"])["flow"])
        assert saved["nodes"] == flow["nodes"]
        assert json.loads(next(n for n in flow["nodes"] if n["id"] == "shop")["configJson"]) == config
        run = call("RunService/StartRun", flowId=flow["id"], draft=flow, inputJson="[{}]")["runId"]
        call("RunService/WatchRun", runId=run)
        data = call("RunService/GetNodeData", runId=run, nodeId="map", side="DATA_SIDE_OUTPUT")
        assert json.loads(data["itemsJson"]) == expected, data
        if not expected:
            assert call("RunService/GetRun", runId=run)["state"]["run"]["status"] == "succeeded"
            assert data.get("status", "skipped") == "skipped", data

    split = [{"n": 7}, {"n": 8}]
    if previous:
        save(previous, {}, "{{ $json.entity_id }}", split)
        original = flow["nodes"]
        version = flow["draftVersion"]
        call("VersionService/PublishFlow", flowId=flow["id"], expectedDraftVersion=version,
             expectedPublishedVersion=flow.get("publishedVersion", "0"))
        flow.update(call("FlowService/GetFlow", id=flow["id"])["flow"])
    save(candidate, {}, "{{ $json.total_count }}", [{"n": 2}])
    # A direct API save must enforce the same pairing as the editor.
    invalid = json.loads(json.dumps(flow))
    shop = next(n for n in invalid["nodes"] if n["id"] == "shop")
    shop["configJson"] = json.dumps(dict(json.loads(shop["configJson"]), resource="order"))
    try:
        call("FlowService/SaveFlow", flow=invalid, expectedDraftVersion=flow["draftVersion"])
    except RuntimeError as error:
        assert "choose a valid operation for resource" in str(error), error
    else:
        raise AssertionError("saved REST request under Orders")
    save(candidate, dict(outputMode="split"), "{{ $json.entity_id }}", split)
    save(candidate, dict(restOutputMode="raw"), "{{ $json.total_count }}", [{"n": 2}])
    save(candidate, dict(outputMode="split", restOutputMode="direct"), "{{ $json.total_count }}", [{"n": 2}])
    save(candidate, {}, "{{ $json.value }}", [{"n": False}], "V1/flag")
    save(candidate, {}, "{{ $json.id }}", [], "V1/empty")
    if previous:
        assert flow["publishedVersion"] == version
        restored = call("VersionService/RestoreVersion", flowId=flow["id"], version=version,
                        expectedDraftVersion=flow["draftVersion"])["flow"]
        assert restored["nodes"] == original
        print("Restored published baseline without replay")
    print("Saved and reopened output settings and downstream expressions passed")


def verify(call, baseline):
    custom = dict(operation="rest.request", path="V1/orders")
    previous = None
    if baseline:
        old = install(call, baseline)
        assert old["version"] == "1.0.1"
        accounts = credentials(call, old)
        check(call, old, accounts, ORDERS, **custom)
        previous = old, accounts["paas"]
    guest = Path("plugin.wasm")
    standalone = install(call, Path("adobe-commerce.wormation-plugin"), guest)
    accounts = credentials(call, standalone)
    custom["resource"] = "rest"
    check(call, standalone, accounts, [PAGE], **custom)
    check(call, standalone, accounts, ORDERS, resource="order", operation="order.list")
    kind, = standalone["kinds"]
    schema, = [t["configSchemaJson"] for t in call("FlowService/ListNodeTypes")["types"] if t["type"] == kind]
    print("Installed schema bytes:", len(schema.encode()))
    fields = [f for f in json.loads(schema)["fields"] if f["name"] != "credential"]
    assert [f["name"] for f in fields[:2]] == ["resource", "operation"]
    assert fields[1]["dependsOn"] == "resource"
    assert all(f["searchable"] and not f["runtimeExpression"] for f in fields[:2])
    calls.clear()
    paths = ["empty", "mixed", "flag", "null", "blank"]
    result = integration.run(call, kind, dict(resource="rest", operation="rest.request", credential=accounts["paas"],
                                              path="V1/{path}"), [{"path": p} for p in paths])
    assert json.loads(result["itemsJson"]) == [{"value": v} for v in (1, None, [2], 1, False)] + [{}, {}]
    assert calls == ["/rest/de/V1/" + p for p in paths]
    drafts(call, (standalone, accounts["paas"]), previous)
    provider = install(call, SHARED / "adobe-commerce-credentials.wormation-plugin")
    shared = credentials(call, provider)
    for name, component in (("adobe-commerce", SHARED / "commerce.wasm"), ("order-sync", SHARED / "order-sync.wasm")):
        consumer = install(call, SHARED / (name + ".wormation-plugin"), component, shared.values())
        assert consumer["providerPin"] == provider["providerPin"]
        if name == "order-sync":
            check(call, consumer, shared, ORDERS)
        else:
            assert consumer["digest"] == standalone["digest"]
            check(call, consumer, shared, [PAGE], **custom)


if __name__ == "__main__":
    integration.SERVER = Path(os.environ.get("WORMATION_SERVER", integration.SERVER)).resolve()
    root = integration.WORKER.parents[1]
    assert (root / "oauth-revision").read_bytes() == (root / "revision").read_bytes()
    with tempfile.TemporaryFile() as logs:
        with integration.tenant(respond, log=logs) as api:
            verify(api, Path(sys.argv[1]) if len(sys.argv) > 1 else None)
        logs.seek(0)
        output = logs.read()
        assert all(secret.encode() not in output for secret in [SECRET, *TOKENS.values()])
