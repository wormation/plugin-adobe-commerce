#!/bin/sh
# Opt in only on the catalog's disposable, already provisioned Mage-OS bench.
set -eu
cd "$(dirname "$0")"
container=plugin-bench-commerce-1
shop() { docker exec -u www-data -w /var/www/html "$container" "$@"; }
test "$(shop php bin/magento config:show web/secure/base_url)" = "https://commerce.bench.test/"
shop test ! -e app/code/Wormation/TestHelper
shop mkdir -p app/code/Wormation
docker cp Wormation/TestHelper "$container:/var/www/html/app/code/Wormation/"
shop php bin/magento module:enable Wormation_TestHelper
shop php bin/magento setup:upgrade --keep-generated --quiet
shop mkdir -m 700 var/wormation-test
# No Admin setting: enable the method only in this throwaway database.
shop php -r '
    require "app/bootstrap.php";
    $objects = Magento\Framework\App\Bootstrap::create(BP, $_SERVER)->getObjectManager();
    $objects->get(Magento\Framework\App\Config\Storage\WriterInterface::class)
        ->save("payment/wormation_test/active", "1");
'
shop php bin/magento cache:clean config
