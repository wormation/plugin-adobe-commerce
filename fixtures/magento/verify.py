"""Exercise invoice capture (and legacy v3 void) through the installed plugin."""
import argparse
import hashlib
import json
from pathlib import Path
from urllib.parse import urlencode

import bench
from commerce.check import installed, order, seed, shop


HERE = Path(__file__).resolve().parent


def ledger(reference, suffix):
    path = f"var/wormation-test/{reference}.{suffix}"
    value = bench.compose("exec", "-T", "commerce", "php", "-r",
                          'echo is_file($argv[1]) ? file_get_contents($argv[1]) : "null";', path)
    return json.loads(value)


def snapshot(key, invoice, reference):
    placed = shop(f"orders/{key}")
    payment = placed["payment"]
    doc = shop(f"invoices/{invoice}")
    assert payment["method"] == "wormation_test" and payment["base_amount_authorized"] == 24
    assert placed["entity_id"] == doc["order_id"] == key and doc["entity_id"] == invoice
    assert placed["base_grand_total"] == doc["base_grand_total"] == 24
    assert reference == "wt-" + placed["increment_id"] and placed["base_currency_code"] == "USD"
    prefix = "searchCriteria[filter_groups][0][filters][0]"
    query = urlencode({prefix + "[field]": "order_id", prefix + "[value]": key})
    transactions = {}
    for row in shop(f"transactions?{query}")["items"]:
        assert row["order_id"] == key and row["payment_id"] == payment["entity_id"]
        assert row["txn_id"] not in transactions
        transactions[row["txn_id"]] = [row["txn_type"], row["is_closed"], row["parent_txn_id"]]
    return dict(state=doc["state"], invoiceTransaction=doc.get("transaction_id"),
                canVoid=doc.get("can_void_flag"), paid=placed.get("total_paid") or 0,
                invoiced=placed["total_invoiced"], due=placed["total_due"],
                last=payment["last_trans_id"], transactions=transactions,
                authorization=ledger(reference, "auth"), result=ledger(reference, "result"))


def exercise(kind, account, action):
    key = int(order(payment="wormation_test"))
    reference = "wt-" + shop(f"orders/{key}")["increment_id"]
    invoice = int(bench.compose("exec", "-T", "-u", "www-data", "commerce", "php", "--", str(key), action,
                                stdin=(HERE / "invoice.php").read_text()))
    before = snapshot(key, invoice, reference)
    auth = dict(reference=reference, cents=2400, currency="USD")
    assert before == dict(state=1, invoiceTransaction=None, canVoid=1 if action == "void" else None,
                          paid=0, invoiced=24, due=24,
                          last=reference, transactions={reference: ["authorization", 0, None]},
                          authorization=auth, result=None), before
    op = f"invoice.{action}"
    print(f"{op}: order {key}, open invoice {invoice}, {reference} authorized USD 24", flush=True)
    status, rows, _ = bench.run(kind, dict(credential=account, resource="invoice", operation=op,
                                           id=str(invoice), confirm=True))
    after = snapshot(key, invoice, reference)
    tx = f"{reference}-{action}"
    capture = action == "capture"
    node = (status == "succeeded" and len(rows) == 1 and rows[0].get("invoiceId") == invoice
            and rows[0].get("result") is True)
    gateway = after["authorization"] == auth and after["result"] == dict(auth, action=action, transaction=tx)
    persisted = (after["transactions"] == {reference: ["authorization", 1, None], tx: [action, 1, reference]}
                 and after["last"] == tx and after["state"] == (2 if capture else 3)
                 and after["paid"] == after["invoiced"] == (24 if capture else 0)
                 and after["due"] == (0 if capture else 24)
                 and (not capture or after["invoiceTransaction"] == tx))
    print(f"{op}: node={node}, test payment={gateway}, Magento persistence={persisted}")
    return dict(order=key, invoice=invoice, before=before, after=after, node=node,
                gateway=gateway, persisted=persisted, passed=node and gateway and persisted)


def main():
    if not __debug__:
        raise SystemExit("Run without -O so the checks are active.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    args = parser.parse_args()
    assert "Wormation_TestHelper" in shop("modules")
    for path in (HERE / "Wormation/TestHelper").rglob("*"):
        if path.is_file():
            target = "app/code/" + str(path.relative_to(HERE))
            digest = bench.compose("exec", "-T", "commerce", "sha256sum", target).split()[0]
            assert digest == hashlib.sha256(path.read_bytes()).hexdigest(), target
    bundle = args.bundle.read_bytes()
    plugin, _ = installed(bundle)
    kind = bench.node(plugin, "adobecommerce.invoice")
    assert kind.endswith(f"@{plugin['version']}:{plugin['digest']}")
    report = dict(sha256=hashlib.sha256(bundle).hexdigest(), kind=kind, operations={},
                  wormation=bench.env()["WORMATION_VERSION"],
                  service=bench.compose("exec", "-T", "-u", "www-data", "commerce", "php", "bin/magento", "--version"),
                  paymentMethod="Wormation_TestHelper")
    path = bench.STATE / f"payments-{plugin['version']}.json"
    print(kind, path)
    actions = {"3": ("capture", "void"), "4": ("capture",)}[plugin["version"].split(".")[0]]
    seed()
    account = bench.credential(plugin, "access token", "Disposable payment checks",
                               origin="https://commerce.bench.test", token=(bench.STATE / "co-token").read_text().strip())
    for action in actions:
        report["operations"]["invoice." + action] = exercise(kind, account, action)
        path.write_text(json.dumps(report, indent=2) + "\n")
    if not all(row["passed"] for row in report["operations"].values()):
        raise SystemExit("Incomplete payment verification. Inspect the report before any further action.")


if __name__ == "__main__":
    main()
