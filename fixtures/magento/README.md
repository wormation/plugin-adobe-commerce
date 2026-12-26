# Wormation_TestHelper

Test the installed Invoices node against Magento's own capture endpoint
on the disposable catalog bench. Only v3 also exercises void. The module supplies a local
payment method, `wormation_test`. It adds no REST routes, replaces no
Magento services and never contacts a payment provider.

**Use only on a fresh bench.** The method is disabled by default and checks
the configured secure base URL (`https://commerce.bench.test/`). It accepts
only full USD payments for the synthetic buyer `ada@example.test`. Do not
install this module on a live shop or use it to process real orders.

## Run from the plugin checkout

Use Docker, Python 3 and the sibling `plugin-catalog` checkout with the
Commerce bench's `order(payment=...)` support. Start with a reviewed
`adobe-commerce.wormation-plugin` bundle. For a local build see
[Build and test](../../README.md#build-and-test).

```sh
catalog=../../plugin-catalog
WORMATION_VERSION=v0.68.0 python3 "$catalog/bench/bench.py" up commerce
"$catalog/bench/setup.sh" commerce
sh fixtures/magento/install.sh
PYTHONPATH="$catalog/bench" python3 fixtures/magento/verify.py adobe-commerce.wormation-plugin
```

`install.sh` copies `Wormation/TestHelper` into `app/code/` in
`plugin-bench-commerce-1`, runs the Magento upgrade and enables the method
in the disposable database. `verify.py` checks the installed module files
against this checkout and the installed node against the bundle digest.
It creates one USD 24 guest order per action. `invoice.php` registers
open invoices and copies the payment's void eligibility to the v3 void fixture.
Creating an invoice via REST with `capture: false` would pay it offline.

Each confirmed operation runs once. Inspect the private
`bench/.state/payments-<version>.json` in the catalog checkout. It contains
the node result check, the local payment records and fresh REST reads.
The method writes an authorization and at most one capture or void per
order under `var/wormation-test/` outside the web root. An existing outcome
blocks a second action even if Magento still shows an open authorization.

| Action | Required read-back |
|---|---|
| Capture | Matching payment record, closed authorization and linked capture, paid invoice, USD 24 paid and zero due. |
| Void (v3 only) | Matching payment record, closed authorization and linked void, canceled invoice, zero invoiced and paid, USD 24 due. |

The verifier exits nonzero if any check fails. On Mage-OS
4.2.0 the void request returned success and the method recorded the void,
but Magento retained the open invoice and authorization. Keep this failure
visible. Inspect the records before any further action. These checks cover
the Magento integration; external gateway settlement requires separate tests.

After review, remove the disposable shop, ledger, credentials and reports:

```sh
python3 "$catalog/bench/bench.py" down
```
