-- Verification (KYC/KYB) documents and review decisions.
--
-- Files live in object storage (local disk in development); this table holds
-- metadata and a SHA-256 of the content. Replacing a document marks the old row
-- superseded, so review history stays intact. Documents can only change while
-- the verification is not started or was rejected (enforced by the API).

CREATE TABLE verification_documents (
    id                      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    verification_record_id  uuid NOT NULL REFERENCES verification_records (id),
    organization_id         uuid NOT NULL REFERENCES organizations (id),
    kind                    text NOT NULL CHECK (kind IN (
                                'certificate_of_registration', 'tin_certificate', 'representative_id',
                                'proof_of_address', 'owner_id', 'company_registration')),
    file_name               text NOT NULL,
    content_type            text NOT NULL CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png')),
    size_bytes              bigint NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 10485760),
    sha256                  bytea NOT NULL CHECK (octet_length(sha256) = 32),
    storage_key             text NOT NULL UNIQUE,
    uploaded_by             uuid NOT NULL REFERENCES users (id),
    uploaded_at             timestamptz NOT NULL DEFAULT now(),
    superseded_at           timestamptz,
    CONSTRAINT verification_documents_file_name_length CHECK (char_length(file_name) BETWEEN 1 AND 200)
);
-- One current document per kind per verification.
CREATE UNIQUE INDEX verification_documents_one_current
    ON verification_documents (verification_record_id, kind) WHERE superseded_at IS NULL;
CREATE INDEX verification_documents_org_idx ON verification_documents (organization_id);

-- One verification record per organization (developer organizations get theirs
-- when they first open the verification page).
CREATE UNIQUE INDEX verification_records_one_per_org ON verification_records (organization_id);
