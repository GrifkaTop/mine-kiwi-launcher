use std::sync::OnceLock;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::Full;
use hyper::{Response, StatusCode, body::Bytes};

pub(super) enum CallbackPage {
    Success,
    Failed,
    Invalid,
}

impl CallbackPage {
    pub(super) fn response(self) -> Response<Full<Bytes>> {
        let (status, variant, title, description) = match self {
            Self::Success => (
                StatusCode::OK,
                "success",
                "Вход выполнен",
                "Можно закрыть эту вкладку и вернуться в лаунчер.",
            ),
            Self::Failed => (
                StatusCode::OK,
                "problem",
                "Вход не завершён",
                "Вернитесь в лаунчер и начните вход через Ely.by заново.",
            ),
            Self::Invalid => (
                StatusCode::BAD_REQUEST,
                "problem",
                "Ссылка больше не действует",
                "Откройте вкладку «Аккаунт» в лаунчере и начните новый вход.",
            ),
        };
        static ART: OnceLock<String> = OnceLock::new();
        let art = ART.get_or_init(|| {
            STANDARD.encode(include_bytes!("../../../../packaging/kiwi-valley.png"))
        });
        let body = include_str!("elyby_callback.html")
            .replace("%%VARIANT%%", variant)
            .replace("%%TITLE%%", title)
            .replace("%%DESCRIPTION%%", description)
            .replace("%%ART%%", art);
        Response::builder()
            .status(status)
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .header("Referrer-Policy", "no-referrer")
            .header("X-Content-Type-Options", "nosniff")
            .header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; img-src data:; script-src 'sha256-BSHIA8uyEksveTZNsWDdE7q9p6Oqa/LdAOuySBi6RJg='; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
            .body(Full::new(Bytes::from(body)))
            .expect("valid callback response")
    }
}
