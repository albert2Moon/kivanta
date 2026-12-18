-- Airtel Money credentials (client id and secret, disbursement PIN) can be
-- stored from Control like MTN's and Africa's Talking's.
ALTER TABLE provider_credentials DROP CONSTRAINT provider_credentials_provider_check;
ALTER TABLE provider_credentials ADD CONSTRAINT provider_credentials_provider_check
    CHECK (provider IN ('mtn_momo_ug', 'mtn_momo_disbursement_ug', 'africastalking',
                        'airtel_money_ug'));
