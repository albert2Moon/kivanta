-- MTN's Disbursement product (payouts) has its own subscription key, API user
-- and API key, stored as a separate provider in Control.
ALTER TABLE provider_credentials DROP CONSTRAINT provider_credentials_provider_check;
ALTER TABLE provider_credentials ADD CONSTRAINT provider_credentials_provider_check
    CHECK (provider IN ('mtn_momo_ug', 'mtn_momo_disbursement_ug', 'africastalking'));
