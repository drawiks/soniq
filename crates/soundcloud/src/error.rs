#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SoundCloudError {
    #[error("Нужно войти в SoundCloud")]
    AuthRequired,
    #[error("Слишком много запросов. Попробуйте позже.")]
    RateLimited,
    #[error("Доступ ограничен SoundCloud: {0}")]
    Unavailable(String),
    #[error("Ошибка SoundCloud: {0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, SoundCloudError>;

impl From<sc_rs_v2::Error> for SoundCloudError {
    fn from(error: sc_rs_v2::Error) -> Self {
        match &error {
            sc_rs_v2::Error::AuthRequired => Self::AuthRequired,
            sc_rs_v2::Error::Api(api) if api.is_rate_limited() => Self::RateLimited,
            sc_rs_v2::Error::Api(api) if api.is_unauthorized() => Self::AuthRequired,
            sc_rs_v2::Error::Api(api) if api.is_forbidden() => {
                Self::Unavailable("трек или раздел недоступен в вашем регионе или аккаунте".into())
            }
            _ => Self::Other(error.to_string()),
        }
    }
}

