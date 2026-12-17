-- Foundation: shared helpers used by every later migration.
-- All timestamps are `timestamptz` and the database session timezone is UTC.

CREATE OR REPLACE FUNCTION kv_set_updated_at() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

-- Used for append-only tables (audit logs). Any UPDATE/DELETE raises.
CREATE OR REPLACE FUNCTION kv_prevent_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION '% is append-only', TG_TABLE_NAME USING ERRCODE = 'insufficient_privilege';
END;
$$;
