<?php

// Runs every synthetic case in ../cases/*.json through genkgo/camt 2.11.0 and writes
// ../fixtures/<group>.json with a provenance header.
//
// Synthetic IBAN templates of the form `{{SYNTHETIC_VALID_IBAN:<CC>:<BBAN>}}` are expanded in
// memory right before invoking genkgo/camt and replaced back with the template token when writing
// fixtures so no checksum-valid IBAN literal is ever written to disk.

declare(strict_types=1);

date_default_timezone_set('UTC');

require __DIR__ . '/vendor/autoload.php';

use Genkgo\Camt\Camt052;
use Genkgo\Camt\Camt053;
use Genkgo\Camt\Camt054;
use Genkgo\Camt\Config;
use Genkgo\Camt\Decoder\Date as DateDecoder;
use Genkgo\Camt\DTO;
use Genkgo\Camt\Iban;
use Genkgo\Camt\MessageFormatInterface;
use Genkgo\Camt\Reader;
use Genkgo\Camt\Util\MoneyFactory;
use Money\Money;

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true, flags: JSON_THROW_ON_ERROR);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

$caseFiles = glob($casesDir . '/*.json') ?: [];
sort($caseFiles);

foreach ($caseFiles as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        $out[] = ['id' => $case['id'], 'out' => dispatch($case)];
    }
    $fixture = [
        'generated_by' => [
            'generator' => 'conformance/php/generate.php',
            'php' => PHP_VERSION,
            'packages' => $versions,
        ],
        'group' => $group,
        'cases' => $out,
    ];
    file_put_contents(
        "$outDir/$group.json",
        json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n"
    );
}

/**
 * Computes a mathematically valid ISO 13616 IBAN in memory from country + synthetic BBAN.
 */
function computeSyntheticIban(string $country, string $bban): string
{
    $rearranged = strtoupper($bban . $country . '00');
    $rem = 0;
    $len = strlen($rearranged);
    for ($i = 0; $i < $len; $i++) {
        $ch = $rearranged[$i];
        if (ctype_digit($ch)) {
            $rem = ($rem * 10 + (int) $ch) % 97;
        } else {
            $val = ord($ch) - ord('A') + 10;
            $rem = ($rem * 100 + $val) % 97;
        }
    }
    $check = str_pad((string) (98 - $rem), 2, '0', STR_PAD_LEFT);
    return strtoupper($country) . $check . strtoupper($bban);
}

/**
 * Expands `{{SYNTHETIC_VALID_IBAN:<CC>:<BBAN>}}` (and optional `:spaced` / `:lower` modifier)
 * in `$input`, returning `[$expanded, $redactions]` where `$redactions` maps computed IBAN ->
 * canonical placeholder token `{{SYNTHETIC_VALID_IBAN:<CC>:<BBAN>}}`.
 *
 * @return array{0: string, 1: array<string, string>}
 */
function expandTemplates(string $input): array
{
    $redactions = [];
    $expanded = (string) preg_replace_callback(
        '/\{\{SYNTHETIC_VALID_IBAN:([A-Z]{2}):([A-Z0-9]+)(?::(spaced|lower|spaced_lower))?\}\}/',
        static function (array $m) use (&$redactions): string {
            $cc = $m[1];
            $bban = $m[2];
            $mod = $m[3] ?? '';
            $iban = computeSyntheticIban($cc, $bban);
            $canonicalToken = "{{SYNTHETIC_VALID_IBAN:{$cc}:{$bban}}}";
            $redactions[$iban] = $canonicalToken;

            if ($mod === 'spaced') {
                return trim(chunk_split($iban, 4, ' '));
            }
            if ($mod === 'lower') {
                return strtolower($iban);
            }
            if ($mod === 'spaced_lower') {
                return strtolower(trim(chunk_split($iban, 4, ' ')));
            }
            return $iban;
        },
        $input
    );
    return [$expanded, $redactions];
}

/**
 * Replaces every runtime-computed IBAN back with its canonical placeholder token so no
 * checksum-valid IBAN literal is ever persisted to disk.
 *
 * @param array<string, string> $redactions
 */
function redactValue(mixed $value, array $redactions): mixed
{
    if ($redactions === []) {
        return $value;
    }
    if (is_string($value)) {
        return str_replace(array_keys($redactions), array_values($redactions), $value);
    }
    if (is_array($value)) {
        $result = [];
        foreach ($value as $k => $v) {
            $result[$k] = redactValue($v, $redactions);
        }
        return $result;
    }
    return $value;
}

function makeMessageFormat(string $msgId): MessageFormatInterface
{
    return match ($msgId) {
        'camt.052.001.01' => new Camt052\MessageFormat\V01(),
        'camt.052.001.02' => new Camt052\MessageFormat\V02(),
        'camt.052.001.04' => new Camt052\MessageFormat\V04(),
        'camt.052.001.06' => new Camt052\MessageFormat\V06(),
        'camt.052.001.08' => new Camt052\MessageFormat\V08(),
        'camt.053.001.02' => new Camt053\MessageFormat\V02(),
        'camt.053.001.03' => new Camt053\MessageFormat\V03(),
        'camt.053.001.04' => new Camt053\MessageFormat\V04(),
        'camt.053.001.08' => new Camt053\MessageFormat\V08(),
        'camt.054.001.02' => new Camt054\MessageFormat\V02(),
        'camt.054.001.04' => new Camt054\MessageFormat\V04(),
        'camt.054.001.08' => new Camt054\MessageFormat\V08(),
        default => throw new InvalidArgumentException("Unknown msgId {$msgId}"),
    };
}

/** @param array<string, mixed> $case */
function makeConfig(array $case): Config
{
    if (isset($case['formats']) && is_array($case['formats'])) {
        $config = new Config();
        foreach ($case['formats'] as $fmt) {
            $config->addMessageFormat(makeMessageFormat((string) $fmt));
        }
    } else {
        $config = Config::getDefault();
    }

    if (($case['xsd_validation'] ?? true) === false) {
        $config->disableXsdValidation();
    }

    return $config;
}

/** @return array<string, mixed> */
function dumpMoney(?Money $money): ?array
{
    if ($money === null) {
        return null;
    }
    return [
        'amount' => $money->getAmount(),
        'currency' => $money->getCurrency()->getCode(),
    ];
}

function dumpDate(?DateTimeImmutable $date): ?string
{
    if ($date === null) {
        return null;
    }
    return $date->format(DateTimeInterface::ATOM);
}

/** @return array<string, mixed> */
function dumpAccount(DTO\Account $account): array
{
    if ($account instanceof DTO\IbanAccount) {
        return [
            'kind' => 'iban',
            'identification' => $account->getIdentification(),
            'iban' => $account->getIban()->getIban(),
            'name' => $account->getName(),
        ];
    }
    if ($account instanceof DTO\OtherAccount) {
        return [
            'kind' => 'other',
            'identification' => $account->getIdentification(),
            'scheme_name' => $account->getSchemeName(),
            'issuer' => $account->getIssuer(),
        ];
    }
    if ($account instanceof DTO\BBANAccount) {
        return [
            'kind' => 'bban',
            'identification' => $account->getIdentification(),
            'bban' => $account->getBban(),
        ];
    }
    if ($account instanceof DTO\UPICAccount) {
        return [
            'kind' => 'upic',
            'identification' => $account->getIdentification(),
            'upic' => $account->getUpic(),
        ];
    }
    if ($account instanceof DTO\ProprietaryAccount) {
        return [
            'kind' => 'proprietary',
            'identification' => $account->getIdentification(),
            'id' => $account->getId(),
        ];
    }
    return [
        'kind' => 'unknown',
        'identification' => $account->getIdentification(),
    ];
}

/** @return array<string, mixed>|null */
function dumpAddress(?DTO\Address $address): ?array
{
    if ($address === null) {
        return null;
    }
    return [
        'country' => $address->getCountry(),
        'country_sub_division' => $address->getCountrySubDivision(),
        'department' => $address->getDepartment(),
        'sub_department' => $address->getSubDepartment(),
        'street_name' => $address->getStreetName(),
        'building_number' => $address->getBuildingNumber(),
        'post_code' => $address->getPostCode(),
        'town_name' => $address->getTownName(),
        'address_lines' => $address->getAddressLines(),
    ];
}

/** @return array<string, mixed>|null */
function dumpContactDetails(?DTO\ContactDetails $contact): ?array
{
    if ($contact === null) {
        return null;
    }
    return [
        'name_prefix' => $contact->getNamePrefix(),
        'name' => $contact->getName(),
        'phone_number' => $contact->getPhoneNumber(),
        'mobile_number' => $contact->getMobileNumber(),
        'fax_number' => $contact->getFaxNumber(),
        'email_address' => $contact->getEmailAddress(),
        'other' => $contact->getOther(),
    ];
}

/** @return array<string, mixed>|null */
function dumpIdentification(?DTO\Identification $id): ?array
{
    if ($id === null) {
        return null;
    }
    if ($id instanceof DTO\OrganisationIdentification) {
        return [
            'kind' => 'organisation',
            'identification' => $id->getIdentification(),
            'bic' => $id->getBic(),
            'ibei' => $id->getIbei(),
            'bei' => $id->getBei(),
            'eangln' => $id->getEangln(),
            'chips_universal_id' => $id->getChipsUniversalId(),
            'duns' => $id->getDuns(),
            'bank_party_id' => $id->getBankPartyId(),
            'tax_id' => $id->getTaxId(),
            'issuer' => $id->getIssuer(),
            'other_id' => $id->getOtherId(),
            'other_issuer' => $id->getOtherIssuer(),
            'other_scheme_name' => $id->getOtherSchemeName(),
            'other_type' => $id->getOtherType(),
        ];
    }
    if ($id instanceof DTO\PrivateIdentification) {
        return [
            'kind' => 'private',
            'identification' => $id->getIdentification(),
            'birth_date' => dumpDate($id->getBirthDate()),
            'province_of_birth' => $id->getProvinceOfBirth(),
            'city_of_birth' => $id->getCityOfBirth(),
            'country_of_birth' => $id->getCountryOfBirth(),
            'other_id' => $id->getOtherId(),
            'other_issuer' => $id->getOtherIssuer(),
            'other_scheme_name' => $id->getOtherSchemeName(),
        ];
    }
    return ['kind' => 'unknown', 'identification' => $id->getIdentification()];
}

/** @return array<string, mixed>|null */
function dumpPagination(?DTO\Pagination $p): ?array
{
    if ($p === null) {
        return null;
    }
    return [
        'page_number' => $p->getPageNumber(),
        'last_page' => $p->isLastPage(),
    ];
}

/** @return array<string, mixed>|null */
function dumpBankTransactionCode(?DTO\BankTransactionCode $code): ?array
{
    if ($code === null) {
        return null;
    }
    $domain = null;
    if ($code->getDomain() !== null) {
        $d = $code->getDomain();
        $ref = new ReflectionProperty(DTO\DomainBankTransactionCode::class, 'family');
        $family = $ref->isInitialized($d) ? [
            'code' => $d->getFamily()->getCode(),
            'sub_family_code' => $d->getFamily()->getSubFamilyCode(),
        ] : null;
        $domain = [
            'code' => $d->getCode(),
            'family' => $family,
        ];
    }
    $proprietary = $code->getProprietary() !== null ? [
        'code' => $code->getProprietary()->getCode(),
        'issuer' => $code->getProprietary()->getIssuer(),
    ] : null;

    return [
        'domain' => $domain,
        'proprietary' => $proprietary,
    ];
}

/** @return array<string, mixed>|null */
function dumpCharges(?DTO\Charges $charges): ?array
{
    if ($charges === null) {
        return null;
    }
    $records = [];
    $amtProp = new ReflectionProperty(DTO\ChargesRecord::class, 'amount');
    $idProp = new ReflectionProperty(DTO\ChargesRecord::class, 'identification');
    foreach ($charges->getRecords() as $rec) {
        $records[] = [
            'amount' => $amtProp->isInitialized($rec) ? dumpMoney($rec->getAmount()) : null,
            'charges_included_indicator' => $rec->getChargesIncludedIndicator(),
            'identification' => $idProp->isInitialized($rec) ? $rec->getIdentification() : null,
        ];
    }
    return [
        'total_charges_and_tax_amount' => dumpMoney($charges->getTotalChargesAndTaxAmount()),
        'records' => $records,
    ];
}

/** @return array<string, mixed> */
function dumpMessage(DTO\Message $message, ?MessageFormatInterface $format): array
{
    $gh = $message->getGroupHeader();
    $origQuery = null;
    if ($gh instanceof Camt054\DTO\V04\GroupHeader && $gh->getOriginalBusinessQuery() !== null) {
        $q = $gh->getOriginalBusinessQuery();
        $origQuery = [
            'message_id' => $q->getMessageId(),
            'message_name_id' => $q->getMessageNameId(),
            'created_on' => dumpDate($q->getCreatedOn()),
        ];
    }
    $rcpt = null;
    if ($gh->getMessageRecipient() !== null) {
        $r = $gh->getMessageRecipient();
        $rcpt = [
            'name' => $r->getName(),
            'address' => dumpAddress($r->getAddress()),
            'country_of_residence' => $r->getCountryOfResidence(),
            'contact_details' => dumpContactDetails($r->getContactDetails()),
            'identification' => dumpIdentification($r->getIdentification()),
        ];
    }

    $records = [];
    foreach ($message->getRecords() as $record) {
        $kind = match (true) {
            $record instanceof Camt052\DTO\Report => 'report',
            $record instanceof Camt053\DTO\Statement => 'statement',
            $record instanceof Camt054\DTO\Notification => 'notification',
            default => 'record',
        };
        $createdOn = ($record instanceof DTO\RecordWithBalances || $record instanceof Camt054\DTO\Notification)
            ? dumpDate($record->getCreatedOn())
            : null;
        $balances = [];
        if ($record instanceof DTO\RecordWithBalances) {
            foreach ($record->getBalances() as $bal) {
                $balances[] = [
                    'type' => $bal->getType(),
                    'amount' => dumpMoney($bal->getAmount()),
                    'date' => dumpDate($bal->getDate()),
                ];
            }
        }
        $entries = [];
        foreach ($record->getEntries() as $entry) {
            $details = [];
            foreach ($entry->getTransactionDetails() as $detail) {
                $ref = null;
                if ($detail->getReference() !== null) {
                    $rf = $detail->getReference();
                    $props = [];
                    foreach ($rf->getProprietaries() as $p) {
                        $props[] = ['type' => $p->getType(), 'reference' => $p->getReference()];
                    }
                    $ref = [
                        'message_id' => $rf->getMessageId(),
                        'account_servicer_reference' => $rf->getAccountServicerReference(),
                        'payment_information_id' => $rf->getPaymentInformationId(),
                        'instruction_id' => $rf->getInstructionId(),
                        'end_to_end_id' => $rf->getEndToEndId(),
                        'uuid_end_to_end_reference' => $rf->getUuidEndToEndReference(),
                        'transaction_id' => $rf->getTransactionId(),
                        'mandate_id' => $rf->getMandateId(),
                        'cheque_number' => $rf->getChequeNumber(),
                        'clearing_system_reference' => $rf->getClearingSystemReference(),
                        'account_owner_transaction_id' => $rf->getAccountOwnerTransactionId(),
                        'account_servicer_transaction_id' => $rf->getAccountServicerTransactionId(),
                        'market_infrastructure_transaction_id' => $rf->getMarketInfrastructureTransactionId(),
                        'processing_id' => $rf->getProcessingId(),
                        'proprietaries' => $props,
                    ];
                }
                $parties = [];
                foreach ($detail->getRelatedParties() as $rp) {
                    $pt = $rp->getRelatedPartyType();
                    $role = match (true) {
                        $pt instanceof DTO\UltimateCreditor => 'ultimate_creditor',
                        $pt instanceof DTO\UltimateDebtor => 'ultimate_debtor',
                        $pt instanceof DTO\Creditor => 'creditor',
                        $pt instanceof DTO\Debtor => 'debtor',
                        default => 'other',
                    };
                    $parties[] = [
                        'role' => $role,
                        'name' => $pt->getName(),
                        'address' => dumpAddress($pt->getAddress()),
                        'identification' => dumpIdentification($pt->getIdentification()),
                        'account' => $rp->getAccount() !== null ? dumpAccount($rp->getAccount()) : null,
                    ];
                }
                $agents = [];
                foreach ($detail->getRelatedAgents() as $ra) {
                    $at = $ra->getRelatedAgentType();
                    $role = match (true) {
                        $at instanceof DTO\CreditorAgent => 'creditor_agent',
                        $at instanceof DTO\DebtorAgent => 'debtor_agent',
                        default => 'other',
                    };
                    $agents[] = [
                        'role' => $role,
                        'name' => $at->getName(),
                        'bic' => $at->getBIC(),
                    ];
                }
                $rmt = null;
                if ($detail->getRemittanceInformation() !== null) {
                    $ri = $detail->getRemittanceInformation();
                    $ustrd = [];
                    foreach ($ri->getUnstructuredBlocks() as $u) {
                        $ustrd[] = $u->getMessage();
                    }
                    $strd = [];
                    foreach ($ri->getStructuredBlocks() as $s) {
                        $cri = $s->getCreditorReferenceInformation();
                        $strd[] = [
                            'additional_remittance_information' => $s->getAdditionalRemittanceInformation(),
                            'creditor_reference_information' => $cri !== null ? [
                                'ref' => $cri->getRef(),
                                'code' => $cri->getCode(),
                                'proprietary' => $cri->getProprietary(),
                            ] : null,
                        ];
                    }
                    $legacyCri = $ri->getCreditorReferenceInformation();
                    $rmt = [
                        'message' => $ri->getMessage(),
                        'creditor_reference_information' => $legacyCri !== null ? [
                            'ref' => $legacyCri->getRef(),
                            'code' => $legacyCri->getCode(),
                            'proprietary' => $legacyCri->getProprietary(),
                        ] : null,
                        'unstructured_blocks' => $ustrd,
                        'structured_blocks' => $strd,
                    ];
                }
                $details[] = [
                    'credit_debit_indicator' => $detail->getCreditDebitIndicator(),
                    'reference' => $ref,
                    'related_parties' => $parties,
                    'related_agents' => $agents,
                    'remittance_information' => $rmt,
                    'related_dates' => $detail->getRelatedDates() !== null ? [
                        'acceptance_date_time' => dumpDate($detail->getRelatedDates()->getAcceptanceDateTime()),
                    ] : null,
                    'return_information' => $detail->getReturnInformation() !== null ? [
                        'code' => $detail->getReturnInformation()->getCode(),
                        'additional_information' => $detail->getReturnInformation()->getAdditionalInformation(),
                    ] : null,
                    'additional_transaction_information' => $detail->getAdditionalTransactionInformation() !== null
                        ? (string) $detail->getAdditionalTransactionInformation()
                        : null,
                    'bank_transaction_code' => dumpBankTransactionCode($detail->getBankTransactionCode()),
                    'charges' => dumpCharges($detail->getCharges()),
                    'amount_details' => dumpMoney($detail->getAmountDetails()),
                    'amount' => dumpMoney($detail->getAmount()),
                ];
            }
            $entries[] = [
                'index' => $entry->getIndex(),
                'amount' => dumpMoney($entry->getAmount()),
                'credit_debit_indicator' => $entry->getCreditDebitIndicator(),
                'booking_date' => dumpDate($entry->getBookingDate()),
                'value_date' => dumpDate($entry->getValueDate()),
                'additional_info' => $entry->getAdditionalInfo(),
                'reversal_indicator' => $entry->getReversalIndicator(),
                'reference' => $entry->getReference(),
                'account_servicer_reference' => $entry->getAccountServicerReference(),
                'batch_payment_id' => $entry->getBatchPaymentId(),
                'status' => $entry->getStatus(),
                'bank_transaction_code' => dumpBankTransactionCode($entry->getBankTransactionCode()),
                'charges' => dumpCharges($entry->getCharges()),
                'transaction_details' => $details,
            ];
        }
        $records[] = [
            'kind' => $kind,
            'id' => $record->getId(),
            'created_on' => $createdOn,
            'account' => dumpAccount($record->getAccount()),
            'pagination' => dumpPagination($record->getPagination()),
            'electronic_sequence_number' => $record->getElectronicSequenceNumber(),
            'legal_sequence_number' => $record->getLegalSequenceNumber(),
            'copy_duplicate_indicator' => $record->getCopyDuplicateIndicator(),
            'from_date' => dumpDate($record->getFromDate()),
            'to_date' => dumpDate($record->getToDate()),
            'additional_information' => $record->getAdditionalInformation(),
            'balances' => $balances,
            'entries' => $entries,
        ];
    }

    $iterCount = 0;
    $iterRecordIds = [];
    foreach ($message->getEntries() as $entry) {
        $iterCount++;
        $iterRecordIds[] = $entry->getRecord()->getId();
    }

    return [
        'format' => $format !== null ? [
            'xml_ns' => $format->getXmlNs(),
            'msg_id' => $format->getMsgId(),
            'name' => $format->getName(),
        ] : null,
        'group_header' => [
            'message_id' => $gh->getMessageId(),
            'created_on' => dumpDate($gh->getCreatedOn()),
            'additional_information' => $gh->getAdditionalInformation(),
            'message_recipient' => $rcpt,
            'pagination' => dumpPagination($gh->getPagination()),
            'original_business_query' => $origQuery,
        ],
        'records' => $records,
        'entry_iterator_count' => $iterCount,
        'entry_iterator_record_ids' => $iterRecordIds,
    ];
}

/** @param array<string, mixed> $case */
function dispatch(array $case): array
{
    $fn = (string) $case['fn'];

    if ($fn === 'config.default') {
        $config = Config::getDefault();
        $formats = [];
        foreach ($config->getMessageFormats() as $fmt) {
            $formats[] = [
                'xml_ns' => $fmt->getXmlNs(),
                'msg_id' => $fmt->getMsgId(),
                'name' => $fmt->getName(),
            ];
        }
        return [
            'ok' => true,
            'xsd_validation' => $config->getXsdValidation(),
            'formats' => $formats,
        ];
    }

    if ($fn === 'config.disable_xsd') {
        $config = Config::getDefault();
        $config->disableXsdValidation();
        return [
            'ok' => true,
            'xsd_validation' => $config->getXsdValidation(),
        ];
    }

    if ($fn === 'reader.read_string') {
        [$xml, $redactions] = expandTemplates((string) $case['xml']);
        $config = makeConfig($case);
        $reader = new Reader($config);
        try {
            $prev = libxml_use_internal_errors(true);
            $message = $reader->readString($xml);
            libxml_clear_errors();
            libxml_use_internal_errors($prev);
            return redactValue([
                'ok' => true,
                'message' => dumpMessage($message, $reader->getMessageFormat()),
            ], $redactions);
        } catch (Throwable $e) {
            libxml_clear_errors();
            return redactValue([
                'ok' => false,
                'error_class' => get_class($e),
            ], $redactions);
        }
    }

    if ($fn === 'reader.read_file') {
        $config = makeConfig($case);
        $reader = new Reader($config);
        if (($case['missing'] ?? false) === true) {
            try {
                $reader->readFile('/nonexistent-example-path/missing.xml');
                return ['ok' => true];
            } catch (Throwable $e) {
                return ['ok' => false, 'error_class' => get_class($e)];
            }
        }
        [$xml, $redactions] = expandTemplates((string) $case['xml']);
        $tmp = tempnam(sys_get_temp_dir(), 'camt_case_');
        if ($tmp === false) {
            throw new RuntimeException('tempnam failed');
        }
        file_put_contents($tmp, $xml);
        try {
            $message = $reader->readFile($tmp);
            return redactValue([
                'ok' => true,
                'message' => dumpMessage($message, $reader->getMessageFormat()),
            ], $redactions);
        } catch (Throwable $e) {
            return redactValue([
                'ok' => false,
                'error_class' => get_class($e),
            ], $redactions);
        } finally {
            @unlink($tmp);
        }
    }

    if ($fn === 'iban.parse') {
        [$raw, $redactions] = expandTemplates((string) $case['iban']);
        $compare = isset($case['equals']) ? expandTemplates((string) $case['equals']) : null;
        if ($compare !== null) {
            $redactions = array_merge($redactions, $compare[1]);
        }
        try {
            $iban = new Iban($raw);
            $res = [
                'ok' => true,
                'normalized' => $iban->getIban(),
            ];
            if ($compare !== null) {
                $res['equals'] = $iban->equals($compare[0]);
            }
            return redactValue($res, $redactions);
        } catch (Throwable $e) {
            return redactValue([
                'ok' => false,
                'error_class' => get_class($e),
            ], $redactions);
        }
    }

    if ($fn === 'money.create') {
        $factory = new MoneyFactory();
        $ccy = (string) $case['currency'];
        $amt = (string) $case['amount'];
        $ind = $case['indicator'] ?? null;
        try {
            $xmlAmt = new SimpleXMLElement(sprintf('<Amt Ccy="%s">%s</Amt>', htmlspecialchars($ccy, ENT_XML1), htmlspecialchars($amt, ENT_XML1)));
            $xmlInd = $ind !== null ? new SimpleXMLElement(sprintf('<CdtDbtInd>%s</CdtDbtInd>', htmlspecialchars((string) $ind, ENT_XML1))) : null;
            $money = $factory->create($xmlAmt, $xmlInd);
            return [
                'ok' => true,
                'money' => dumpMoney($money),
            ];
        } catch (Throwable $e) {
            return [
                'ok' => false,
                'error_class' => get_class($e),
            ];
        }
    }

    if ($fn === 'date.decode') {
        $decoder = isset($case['format'])
            ? DateDecoder::fromFormat((string) $case['format'])
            : new DateDecoder();
        try {
            $dt = $decoder->decode((string) $case['value']);
            return [
                'ok' => true,
                'iso' => $dt->format(DateTimeInterface::ATOM),
            ];
        } catch (Throwable $e) {
            return [
                'ok' => false,
                'error_class' => get_class($e),
            ];
        }
    }

    throw new InvalidArgumentException("Unknown case fn: {$fn}");
}
