-- Messages sent from the public contact form. Each new message emails the
-- super admins (staff alert); staff mark it handled in Control.
CREATE TABLE contact_requests (
    id          uuid PRIMARY KEY,
    name        text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    email       text NOT NULL CHECK (length(email) BETWEEN 3 AND 254),
    phone       text CHECK (length(phone) <= 20),
    business    text CHECK (length(business) <= 120),
    topic       text NOT NULL CHECK (topic IN ('getting_started', 'pricing', 'developers', 'partnerships', 'support', 'other')),
    message     text NOT NULL CHECK (length(message) BETWEEN 10 AND 4000),
    ip_address  text,
    user_agent  text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    handled_at  timestamptz,
    handled_by  uuid REFERENCES users(id)
);

CREATE INDEX contact_requests_open ON contact_requests (created_at DESC) WHERE handled_at IS NULL;
