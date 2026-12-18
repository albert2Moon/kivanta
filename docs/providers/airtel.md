# Airtel Money Uganda: API reference for Kivanta

Taken from the Airtel Uganda developer portal (developers.airtel.ug, signed in) on
2026-12-19. Only what Kivanta uses is kept. Example values are Airtel's own
placeholders; no Kivanta keys appear here.

## Base URLs

| Environment | Base URL                        |
|-------------|---------------------------------|
| Staging     | `https://openapiuat.airtel.ug`  |
| Production  | `https://openapi.airtel.ug`     |

The old `openapiuat.airtel.africa` / `openapi.airtel.africa` hosts are deprecated
and "will stop working soon". Use the `.ug` hosts.

Calls are only accepted from the server IPs on the app's **Server IP Allowed List**
(portal → app → Security).

## Common headers

| Header          | Value                        | Where                          |
|-----------------|------------------------------|--------------------------------|
| `Content-Type`  | `application/json`           | requests with a body           |
| `Accept`        | `*/*`                        | all                            |
| `X-Country`     | `UG`                         | all except the token request   |
| `X-Currency`    | `UGX`                        | all except the token request   |
| `Authorization` | `Bearer <access_token>`      | all except the token request   |
| `x-signature`   | AES-encrypted body (see Message signing) | collection payment and refund (when signing is on); optional for disbursement |
| `x-key`         | RSA-encrypted `key:iv`       | with `x-signature`             |

MSISDNs are sent **without the country code**: `752604392`, not `256752604392`.

Every response has a `status` object:

```json
{ "code": "200", "message": "SUCCESS", "result_code": "ESB000010",
  "response_code": "DP00800001006", "success": true }
```

`result_code` is deprecated; use `response_code`. The portal's own examples show
`success: false` on successful enquiries, so Kivanta decides from
`data.transaction.status` and `response_code`, never from `success` alone.

## OAuth2 token

`POST /auth/oauth2/token` (JSON body)

```json
{ "client_id": "…", "client_secret": "…", "grant_type": "client_credentials" }
```

Response: `{ "access_token": "…", "expires_in": "180", "token_type": "bearer" }`.
`expires_in` is a **string**, in seconds. One token covers every product.

## Collection (v2)

### Payment: USSD push

`POST /merchant/v2/payments/`. The payer gets a USSD prompt to enter their PIN.

```json
{
  "reference": "Testing transaction",
  "subscriber": { "country": "UG", "currency": "UGX", "msisdn": "752604392" },
  "transaction": { "amount": 1000, "country": "UG", "currency": "UGX", "id": "random-unique-id" }
}
```

- `reference`: text for the goods or service.
- `transaction.id`: the partner's unique id. Kivanta sends its payment attempt id.
- `subscriber.currency`, `transaction.country` and `transaction.currency` are optional
  for same-country payments.

Response: `data.transaction.status` (for example `SUCCESS`, meaning the request was
accepted, **not** that the payment is done) and `status.response_code`
(`DP00800001006` = in process).

### Transaction enquiry

`GET /standard/v1/payments/{id}`, where `{id}` is the partner's `transaction.id`.
Airtel recommends enquiring **at least three minutes** after the payment call.

```json
{ "data": { "transaction": { "airtel_money_id": "C36…67", "id": "83…88",
  "message": "success", "status": "TS" } }, "status": { … } }
```

| `transaction.status` | Meaning                         | Kivanta outcome |
|----------------------|---------------------------------|-----------------|
| `TS`                 | Transaction success             | Successful (`airtel_money_id` is the provider reference) |
| `TF`                 | Transaction failed              | Failed          |
| `TE`                 | Transaction expired             | Failed          |
| `TIP`                | Transaction in progress         | Pending         |
| `TA`                 | Transaction ambiguous           | Pending (enquire again) |

### Refund (not used)

`POST /standard/v2/payments/refund` with `{ "transaction": { "airtel_money_id": "…" } }`
makes a full refund of a collection. Kivanta refunds through Disbursement instead,
the same way as MTN (see `crates/payments/src/refunds.rs`).

### Callbacks

Airtel POSTs to the callback URL set in the app settings. The status can be
intermediate or final.

```json
{
  "transaction": { "id": "BBZMiscxy", "message": "Paid UGX 5,000 to …",
                   "status_code": "TS", "airtel_money_id": "MP210603.1234.L06941" },
  "hash": "zITVAAGYSlzl1WkUQJn81kbpT5drH3koffT8jCkcJJA="
}
```

`hash` is only present when **callback authentication** is turned on in the app
settings. It is `base64(HMAC-SHA256(key = the app's callback private key,
message = the JSON of the "transaction" object))`. Airtel's examples hash the
serialised `transaction` object, so the exact bytes Airtel uses are uncertain.
Kivanta doesn't check the hash. It treats a callback only as a hint and always
confirms with the transaction enquiry (as with MTN).

### Collection response codes

| Code            | Meaning |
|-----------------|---------|
| `DP00800001000` | Ambiguous: enquire for the status |
| `DP00800001001` | Success |
| `DP00800001002` | Incorrect PIN |
| `DP00800001003` | Withdrawal limit exceeded |
| `DP00800001004` | Invalid amount (below minimum) |
| `DP00800001005` | Transaction id invalid (user didn't enter the PIN) |
| `DP00800001006` | In process |
| `DP00800001007` | Not enough balance |
| `DP00800001008` | Refused |
| `DP00800001009` | Do not honour |
| `DP00800001010` | Transaction not permitted to payee |
| `DP00800001024` | Timed out |
| `DP00800001025` | Transaction not found |
| `DP00800001026` | Forbidden: `x-signature` and payload don't match |
| `DP00800001029` | Expired |

## Disbursement (v2)

### Transfer

`POST /standard/v2/disbursements/`

```json
{
  "payee": { "currency": "UGX", "msisdn": "752604392", "name": "Bob" },
  "reference": "AB141",
  "pin": "<RSA-encrypted 4-digit PIN>",
  "transaction": { "amount": 1000, "id": "AB141", "type": "B2C" }
}
```

- `transaction.id`: the partner's unique id. Kivanta sends the payout or refund id.
  Airtel refuses a repeated id with `DP00900001017` (duplicate) or `DP00900001011`,
  so a resend never pays twice.
- `transaction.type`: `B2C` to pay a person, `B2B` to pay a merchant. Kivanta's
  payout numbers are personal MoMo numbers, so it uses `B2C`.
- `pin`: the disbursement wallet PIN, encrypted as described under PIN encryption.
- `x-signature` and `x-key` are optional here.

Response: `data.transaction.status` (`TS`, `TF`, `TA` or `TIP`), with
`airtel_money_id` and `reference_id`.

### Transaction enquiry

`GET /standard/v2/disbursements/{id}?transactionType=B2C`. Recommended at least one
minute after the transfer. `data.transaction.status` is `TS`, `TF`, `TA` or `TIP`;
response code `DP00900001015` means "not found" (Kivanta: unknown, resend with the
same id).

### Disbursement response codes

| Code            | Meaning |
|-----------------|---------|
| `DP00900001000` | Ambiguous: enquire |
| `DP00900001001` | Success |
| `DP00900001003` | Daily transaction limit reached |
| `DP00900001004` | Invalid amount |
| `DP00900001005` | Failed |
| `DP00900001006` | Processing |
| `DP00900001007` | Insufficient funds (Kivanta's wallet) |
| `DP00900001009` | Invalid initiatee |
| `DP00900001010` | Payer not allowed |
| `DP00900001011` | Transaction with similar information already exists |
| `DP00900001012` | Invalid mobile number |
| `DP00900001013` | Refused |
| `DP00900001014` | Timed out: enquire |
| `DP00900001015` | Transaction not found |
| `DP00900001016` | Forbidden: `x-signature` and payload don't match |
| `DP00900001017` | Duplicate transaction id: enquire for the original |

## KYC: user enquiry

`GET /standard/v1/users/{msisdn}`, where `{msisdn}` has no country code.

```json
{ "data": { "first_name": "Dealer", "last_name": "Test1", "grade": "SUBS",
  "is_barred": false, "is_pin_set": false, "msisdn": "12…89",
  "registration": { "status": "SUBS" } }, "status": { … } }
```

Response codes: `DP02200000001` success, `DP02200000002` user not found,
`DP02200000000` failed. Kivanta accepts a payout number only when the user exists
and `is_barred` is false, and shows `first_name last_name` as the registered name.

## Account: balance

`GET /standard/v2/users/balance`. The page also lists a wallet `type` (`DISB`,
`COLL`, `CASHIN`, `CASHOUT`) but doesn't say how to send it.

```json
{ "data": { "balance": "37,600.00", "currency": "UGX", "account_status": "Active" } }
```

The balance is a formatted string with thousands separators. Codes: `DP02100000001`
success, `DP02100000000` failed.

## Encryption

### Encryption keys

`GET /v1/rsa/encryption-keys` (needs the Collection or Disbursement product).

```json
{ "data": { "key_id": 100, "key": "MIG…AB", "valid_upto": "12-08-2024 21:29:26" } }
```

`key` is a base64 X.509 (SubjectPublicKeyInfo) RSA public key. The portal also
shows a public key on the PIN encryption page. Kivanta fetches the key from this
API so it picks up rotations (`valid_upto`).

### PIN encryption

RSA, ECB, PKCS#1 v1.5 padding (the portal says the key length is 1024 bits).
Encrypt the 4-digit PIN as UTF-8 bytes with the public key and base64-encode the
result.

### Message signing (`x-signature`, `x-key`)

Turned on or off for Collection in the app's settings → Security. When on, the
collection payment and refund calls need it.

1. Generate a random AES-256 key and a 128-bit IV.
2. Base64-encode both.
3. `x-signature` = base64(AES/CBC/PKCS5Padding(key, iv, the exact JSON body bytes)).
4. `x-key` = base64(RSA-PKCS#1 v1.5(public key, "base64key:base64iv")).

Airtel decrypts `x-key`, re-encrypts the body it received and compares it with
`x-signature`. A mismatch returns `DP00800001026` or `DP00900001016` (Forbidden).

## Credentials Kivanta needs (never in git)

Enter them in Control → Providers → Airtel Money (stored encrypted), or in the
environment file:

| Name                       | Where it comes from                                      |
|----------------------------|----------------------------------------------------------|
| `AIRTEL_CLIENT_ID`         | Portal → app → Keys (consumer key)                        |
| `AIRTEL_CLIENT_SECRET`     | Portal → app → Keys (consumer secret)                     |
| `AIRTEL_DISBURSEMENT_PIN`  | The disbursement wallet PIN (4 digits), for transfers     |
| `AIRTEL_MESSAGE_SIGNING`   | `true` only if message signing is on in the app settings  |
| `AIRTEL_BASE_URL`          | Optional; the staging host is the default                 |

Callback URL to set in the app settings:
`https://<api host>/v1/provider-callbacks/airtel_money_ug`. Callback
authentication can stay off: callbacks only trigger a transaction enquiry.
