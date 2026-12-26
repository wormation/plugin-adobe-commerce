<?php
declare(strict_types=1);

namespace Wormation\TestHelper\Model;

use Magento\Framework\Exception\LocalizedException;
use Magento\Payment\Model\InfoInterface;
use Magento\Payment\Model\Method\AbstractMethod;
use Magento\Sales\Model\Order\Payment as OrderPayment;
use Magento\Store\Model\ScopeInterface;

/** Local, full-amount authorizations for the disposable Commerce bench only. */
class Payment extends AbstractMethod
{
    protected $_code = 'wormation_test';
    protected $_isGateway = true;
    protected $_canAuthorize = true;
    protected $_canCapture = true;
    protected $_canVoid = true;
    protected $_canUseInternal = false;

    public function isActive($storeId = null)
    {
        return parent::isActive($storeId)
            && $this->_scopeConfig->getValue('web/secure/base_url', ScopeInterface::SCOPE_STORE, $storeId)
                === 'https://commerce.bench.test/';
    }

    public function authorize(InfoInterface $payment, $amount)
    {
        return $this->record($payment, 'authorize', $amount);
    }

    public function capture(InfoInterface $payment, $amount)
    {
        return $this->record($payment, 'capture', $amount);
    }

    public function void(InfoInterface $payment)
    {
        return $this->record($payment, 'void', $payment->getBaseAmountAuthorized());
    }

    private function record(InfoInterface $payment, string $action, $amount): self
    {
        if (!$payment instanceof OrderPayment || !$this->isActive($payment->getOrder()->getStoreId())) {
            throw new LocalizedException(__('Wormation test payments are disabled.'));
        }
        $order = $payment->getOrder();
        $number = (string) $order->getIncrementId();
        if (!ctype_digit($number) || $order->getCustomerEmail() !== 'ada@example.test'
            || $order->getBaseCurrencyCode() !== 'USD' || (float) $amount <= 0
            || (float) $amount !== (float) $order->getBaseGrandTotal()) {
            throw new LocalizedException(__('Expected a full USD payment for the bench buyer.'));
        }

        $reference = 'wt-' . $number;
        $authorization = ['reference' => $reference, 'cents' => (int) round($amount * 100), 'currency' => 'USD'];
        $base = BP . '/var/wormation-test/' . $reference;
        $initial = $action === 'authorize';
        if (!$initial) {
            $parent = $payment->getAuthorizationTransaction();
            if (!$parent || $parent->getIsClosed() || $parent->getTxnId() !== $reference
                || !is_file($base . '.auth') || file_get_contents($base . '.auth') !== json_encode($authorization)) {
                throw new LocalizedException(__('Expected a matching open test authorization.'));
            }
        }

        // Exclusive creation shares one terminal slot across capture and void.
        // A failed write leaves the slot occupied: reconcile instead of retrying.
        $path = $base . ($initial ? '.auth' : '.result');
        $transaction = $initial ? $reference : $reference . '-' . $action;
        $data = $initial ? $authorization : $authorization + ['action' => $action, 'transaction' => $transaction];
        $json = json_encode($data, JSON_THROW_ON_ERROR);
        $file = @fopen($path, 'xb');
        if (!$file) {
            throw new LocalizedException(__('Duplicate test payment or unavailable test ledger.'));
        }
        try {
            if (fwrite($file, $json) !== strlen($json) || !fflush($file)) {
                throw new LocalizedException(__('Could not record test payment.'));
            }
        } finally {
            fclose($file);
        }
        $payment->setTransactionId($transaction);
        $payment->setIsTransactionClosed(!$initial);
        return $this;
    }
}
