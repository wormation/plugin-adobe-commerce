<?php
declare(strict_types=1);

use Magento\Framework\App\Bootstrap;
use Magento\Framework\App\State;
use Magento\Framework\DB\Transaction;
use Magento\Sales\Api\OrderRepositoryInterface;
use Magento\Sales\Model\Service\InvoiceService;

// Run via stdin in the disposable shop. A REST invoice with capture=false
// would pay offline and explicitly disable void, so register an open invoice.
require 'app/bootstrap.php';
$objects = Bootstrap::create(BP, $_SERVER)->getObjectManager();
$objects->get(State::class)->setAreaCode('adminhtml');
$action = $argv[2];
$order = $objects->get(OrderRepositoryInterface::class)->get((int) $argv[1]);
$payment = $order->getPayment();
if ($payment->getMethod() !== 'wormation_test' || !$payment->getMethodInstance()->isActive($order->getStoreId())
    || !$order->canInvoice() || !$payment->canVoid() || !$payment->canCapture()) {
    throw new RuntimeException('Expected an invoiceable test order with an open authorization.');
}

$invoice = $objects->get(InvoiceService::class)->prepareInvoice($order);
$invoice->register();
if ($action === 'void') {
    // On an open invoice Magento consults only this explicit gateway capability.
    $invoice->setCanVoidFlag($payment->canVoid());
}
if (!(($action === 'capture' && $invoice->canCapture()) || ($action === 'void' && $invoice->canVoid()))) {
    throw new RuntimeException('Ineligible test invoice.');
}
$objects->create(Transaction::class)->addObject($invoice)->addObject($order)->save();
echo $invoice->getId();
