-- Payout numbers can be Airtel Money as well as MTN MoMo. Each payout number,
-- payout and refund records which network sends the money.
ALTER TABLE payout_accounts ADD COLUMN provider text NOT NULL DEFAULT 'mtn_momo_ug'
    CHECK (provider IN ('mtn_momo_ug', 'airtel_money_ug'));
ALTER TABLE payouts ADD COLUMN provider text NOT NULL DEFAULT 'mtn_momo_ug'
    CHECK (provider IN ('mtn_momo_ug', 'airtel_money_ug'));
-- A refund goes back over the network the payer used.
ALTER TABLE refunds ADD COLUMN provider text NOT NULL DEFAULT 'mtn_momo_ug'
    CHECK (provider IN ('mtn_momo_ug', 'airtel_money_ug'));
