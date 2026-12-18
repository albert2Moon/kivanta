//! Typed configuration loaded from environment variables.
//!
//! Every variable is documented in `docs/development/environment-variables.md` and
//! listed in `.env.example`. Secrets are wrapped in [`Secret`] so they never appear
//! in `Debug` output. In production, unsafe defaults are rejected at startup.

use std::{env, net::SocketAddr, str::FromStr, time::Duration};

use kivanta_core::secret::Secret;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Test,
    Staging,
    Production,
}

impl AppEnv {
    pub fn is_production(self) -> bool {
        matches!(self, AppEnv::Production)
    }
}

impl FromStr for AppEnv {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "development" => Ok(AppEnv::Development),
            "test" => Ok(AppEnv::Test),
            "staging" => Ok(AppEnv::Staging),
            "production" => Ok(AppEnv::Production),
            other => Err(format!(
                "expected development|test|staging|production, got {other:?}"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Pretty,
    Json,
}

impl FromStr for LogFormat {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "pretty" => Ok(LogFormat::Pretty),
            "json" => Ok(LogFormat::Json),
            other => Err(format!("expected pretty|json, got {other:?}")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogConfig {
    pub format: LogFormat,
    /// `tracing_subscriber::EnvFilter` directive, e.g. `info,kivanta=debug`.
    pub filter: String,
}

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub url: Secret<String>,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct ApiConfig {
    pub env: AppEnv,
    pub bind_addr: SocketAddr,
    pub database: DatabaseConfig,
    pub log: LogConfig,
    /// Browser origins allowed by CORS. Empty means no cross-origin access.
    pub cors_allowed_origins: Vec<String>,
    pub session_ttl: Duration,
    pub request_timeout: Duration,
    /// Trust `X-Forwarded-For` for client IPs (only behind a trusted proxy/BFF).
    pub trust_proxy_headers: bool,
    /// Requests per minute allowed per client on authentication endpoints.
    pub auth_rate_limit_per_minute: u32,
    /// Apply pending migrations on startup (convenient locally; disable in production
    /// and run migrations as a separate release step).
    pub run_migrations: bool,
    /// Directory for uploaded files (development storage; use object storage in production).
    pub storage_dir: std::path::PathBuf,
    /// Encrypts stored secrets: webhook signing secrets, provider credentials (`SECRETS_ENCRYPTION_KEY`).
    pub secrets_key: Secret<[u8; 32]>,
    /// Public web app address for links in messages, e.g. invoice reminders (`APP_BASE_URL`).
    pub app_base_url: String,
}

/// How the worker delivers email.
#[derive(Debug, Clone)]
pub enum EmailTransport {
    /// Log a masked summary and deliver nothing (development fallback; refused in production).
    Log,
    Smtp(SmtpConfig),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpTls {
    /// Plain connection. Only for local catchers such as Mailpit.
    None,
    /// Upgrade with STARTTLS (usually port 587).
    StartTls,
    /// Implicit TLS (usually port 465).
    Tls,
}

impl FromStr for SmtpTls {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "none" => Ok(SmtpTls::None),
            "starttls" => Ok(SmtpTls::StartTls),
            "tls" => Ok(SmtpTls::Tls),
            other => Err(format!("expected none|starttls|tls, got {other:?}")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub tls: SmtpTls,
    pub username: Option<String>,
    pub password: Option<Secret<String>>,
}

#[derive(Debug, Clone)]
pub struct EmailConfig {
    pub transport: EmailTransport,
    /// Sender, e.g. `Kivanta <no-reply@example.com>`.
    pub from: String,
    /// Public URL of the web app, used to build links in emails.
    pub app_base_url: String,
}

impl EmailConfig {
    pub fn from_env(env: AppEnv) -> Result<Self, ConfigError> {
        let transport = match optional("EMAIL_TRANSPORT").as_deref().unwrap_or("log") {
            "log" => EmailTransport::Log,
            "smtp" => EmailTransport::Smtp(SmtpConfig {
                host: required("SMTP_HOST")?,
                port: parse_or("SMTP_PORT", 587)?,
                tls: parse_or("SMTP_TLS", SmtpTls::StartTls)?,
                username: optional("SMTP_USERNAME"),
                password: optional("SMTP_PASSWORD").map(Secret::new),
            }),
            other => {
                return Err(ConfigError::Invalid {
                    name: "EMAIL_TRANSPORT",
                    reason: format!("expected log|smtp, got {other:?}"),
                });
            }
        };
        let config = Self {
            transport,
            from: optional("EMAIL_FROM")
                .unwrap_or_else(|| "Kivanta <no-reply@kivanta.localhost>".to_owned()),
            app_base_url: optional("APP_BASE_URL")
                .unwrap_or_else(|| "http://localhost:3000".to_owned())
                .trim_end_matches('/')
                .to_owned(),
        };
        if env.is_production() {
            match &config.transport {
                EmailTransport::Log => {
                    return Err(ConfigError::Invalid {
                        name: "EMAIL_TRANSPORT",
                        reason: "production requires smtp".into(),
                    });
                }
                EmailTransport::Smtp(smtp) if smtp.tls == SmtpTls::None => {
                    return Err(ConfigError::Invalid {
                        name: "SMTP_TLS",
                        reason: "production requires starttls or tls".into(),
                    });
                }
                EmailTransport::Smtp(_) => {}
            }
            if !config.app_base_url.starts_with("https://") {
                return Err(ConfigError::Invalid {
                    name: "APP_BASE_URL",
                    reason: "production links must use https".into(),
                });
            }
        }
        Ok(config)
    }
}

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub env: AppEnv,
    pub worker_id: String,
    pub database: DatabaseConfig,
    pub log: LogConfig,
    pub poll_interval: Duration,
    pub batch_size: i64,
    /// How long a claimed event stays locked before another worker may reclaim it.
    pub lease: Duration,
    pub health_addr: Option<SocketAddr>,
    pub session_retention: Duration,
    pub email: EmailConfig,
    /// Decrypts stored secrets (`SECRETS_ENCRYPTION_KEY`).
    pub secrets_key: Secret<[u8; 32]>,
}

/// Loads `.env` when present. Never required; real deployments use real env vars.
pub fn load_dotenv() {
    let _ = dotenvy::dotenv();
}

impl ApiConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let env: AppEnv = parse_or("APP_ENV", AppEnv::Development)?;
        let cors_allowed_origins = optional("CORS_ALLOWED_ORIGINS")
            .map(|v| {
                v.split(',')
                    .map(|o| o.trim().trim_end_matches('/').to_owned())
                    .filter(|o| !o.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let config = Self {
            env,
            bind_addr: parse_or("API_BIND_ADDR", SocketAddr::from(([0, 0, 0, 0], 4000)))?,
            database: DatabaseConfig::from_env()?,
            log: LogConfig::from_env(env)?,
            cors_allowed_origins,
            session_ttl: Duration::from_secs(3600 * parse_or::<u64>("SESSION_TTL_HOURS", 24 * 7)?),
            request_timeout: Duration::from_secs(parse_or("API_REQUEST_TIMEOUT_SECS", 30)?),
            trust_proxy_headers: parse_or("API_TRUST_PROXY_HEADERS", false)?,
            auth_rate_limit_per_minute: parse_or("AUTH_RATE_LIMIT_PER_MINUTE", 20)?,
            run_migrations: parse_or("RUN_MIGRATIONS_ON_STARTUP", !env.is_production())?,
            storage_dir: optional("STORAGE_DIR")
                .unwrap_or_else(|| "var/storage".to_owned())
                .into(),
            secrets_key: secrets_key()?,
            app_base_url: optional("APP_BASE_URL")
                .unwrap_or_else(|| "http://localhost:3000".to_owned())
                .trim_end_matches('/')
                .to_owned(),
        };
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if self.env.is_production() && !self.app_base_url.starts_with("https://") {
            return Err(ConfigError::Invalid {
                name: "APP_BASE_URL",
                reason: "production links must use https".into(),
            });
        }
        if self.cors_allowed_origins.iter().any(|o| o == "*") {
            return Err(ConfigError::Invalid {
                name: "CORS_ALLOWED_ORIGINS",
                reason: "wildcard origins are not allowed; list explicit origins".into(),
            });
        }
        if self.env.is_production()
            && self
                .cors_allowed_origins
                .iter()
                .any(|o| o.starts_with("http://"))
        {
            return Err(ConfigError::Invalid {
                name: "CORS_ALLOWED_ORIGINS",
                reason: "production origins must use https".into(),
            });
        }
        Ok(())
    }
}

impl WorkerConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let env: AppEnv = parse_or("APP_ENV", AppEnv::Development)?;
        let default_id = format!("worker-{}", std::process::id());
        Ok(Self {
            env,
            worker_id: optional("WORKER_ID").unwrap_or(default_id),
            database: DatabaseConfig::from_env()?,
            log: LogConfig::from_env(env)?,
            poll_interval: Duration::from_millis(parse_or("WORKER_POLL_INTERVAL_MS", 1000)?),
            batch_size: parse_or("WORKER_BATCH_SIZE", 25)?,
            lease: Duration::from_secs(parse_or("WORKER_LEASE_SECS", 120)?),
            health_addr: optional("WORKER_HEALTH_ADDR")
                .map(|v| parse_value("WORKER_HEALTH_ADDR", &v))
                .transpose()?,
            session_retention: Duration::from_secs(
                3600 * 24 * parse_or::<u64>("SESSION_RETENTION_DAYS", 30)?,
            ),
            email: EmailConfig::from_env(env)?,
            secrets_key: secrets_key()?,
        })
    }
}

impl DatabaseConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Ok(Self {
            url: Secret::new(required("DATABASE_URL")?),
            max_connections: parse_or("DATABASE_MAX_CONNECTIONS", 10)?,
            min_connections: parse_or("DATABASE_MIN_CONNECTIONS", 1)?,
            acquire_timeout: Duration::from_secs(parse_or("DATABASE_ACQUIRE_TIMEOUT_SECS", 5)?),
        })
    }
}

impl LogConfig {
    fn from_env(env: AppEnv) -> Result<Self, ConfigError> {
        let default_format = if env.is_production() {
            LogFormat::Json
        } else {
            LogFormat::Pretty
        };
        Ok(Self {
            format: parse_or("LOG_FORMAT", default_format)?,
            filter: optional("RUST_LOG").unwrap_or_else(|| "info,kivanta=debug".to_owned()),
        })
    }
}

/// `SECRETS_ENCRYPTION_KEY`: 32 random bytes, base64 (`openssl rand -base64 32`).
/// Required in every environment: stored secrets are never kept in clear.
fn secrets_key() -> Result<Secret<[u8; 32]>, ConfigError> {
    use base64::Engine as _;
    const NAME: &str = "SECRETS_ENCRYPTION_KEY";
    let raw = required(NAME)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.as_bytes())
        .map_err(|_| ConfigError::Invalid {
            name: NAME,
            reason: "must be base64 (generate with `openssl rand -base64 32`)".into(),
        })?;
    let key: [u8; 32] = bytes.try_into().map_err(|_| ConfigError::Invalid {
        name: NAME,
        reason: "must decode to exactly 32 bytes".into(),
    })?;
    Ok(Secret::new(key))
}

fn optional(name: &'static str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn required(name: &'static str) -> Result<String, ConfigError> {
    optional(name).ok_or(ConfigError::Missing(name))
}

fn parse_value<T: FromStr>(name: &'static str, raw: &str) -> Result<T, ConfigError>
where
    T::Err: std::fmt::Display,
{
    raw.parse::<T>().map_err(|e| ConfigError::Invalid {
        name,
        reason: e.to_string(),
    })
}

fn parse_or<T: FromStr>(name: &'static str, default: T) -> Result<T, ConfigError>
where
    T::Err: std::fmt::Display,
{
    match optional(name) {
        Some(raw) => parse_value(name, &raw),
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_enums() {
        assert_eq!("production".parse::<AppEnv>(), Ok(AppEnv::Production));
        assert!("prod".parse::<AppEnv>().is_err());
        assert_eq!("json".parse::<LogFormat>(), Ok(LogFormat::Json));
    }

    #[test]
    fn database_url_is_redacted_in_debug() {
        let cfg = DatabaseConfig {
            url: Secret::new("postgres://user:supersecret@db/kivanta".into()),
            max_connections: 1,
            min_connections: 1,
            acquire_timeout: Duration::from_secs(1),
        };
        assert!(!format!("{cfg:?}").contains("supersecret"));
    }
}
