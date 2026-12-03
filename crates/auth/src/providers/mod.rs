mod base;
mod elyby;
mod elyby_callback;
mod microsoft;
mod offline;
mod telegram;

pub(crate) use base::AuthProvider;
pub use base::{AuthProviderConfig, AuthProviderError, AuthProviderType};

pub use elyby::{ELYBY_REGISTRATION_REDIRECT, ElyByAuthProvider};
pub use microsoft::MicrosoftAuthProvider;
pub use offline::OfflineAuthProvider;
pub use telegram::TGAuthProvider;
