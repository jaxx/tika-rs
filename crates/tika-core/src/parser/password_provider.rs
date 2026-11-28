// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.PasswordProvider` and
//! `SimplePasswordProvider`.

use std::fmt::Debug;

use crate::metadata::Metadata;

/// `PasswordProvider`: the password for an encrypted or password-protected
/// document, looked up from its metadata. Lives in the `ParseContext` as
/// `Arc<dyn PasswordProvider>`, where parsers of encrypted formats look
/// for it.
pub trait PasswordProvider: Debug + Send + Sync {
    /// `getPassword(metadata)`: `None` when no password is known (Java
    /// `null`).
    fn get_password(&self, metadata: &Metadata) -> Option<String>;
}

/// `SimplePasswordProvider`: the same configured password for every
/// document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SimplePasswordProvider {
    password: Option<String>,
}

impl SimplePasswordProvider {
    /// `new SimplePasswordProvider(password)`; `default()` is the
    /// no-argument constructor (no password).
    pub fn new(password: impl Into<String>) -> Self {
        SimplePasswordProvider {
            password: Some(password.into()),
        }
    }

    /// `getPassword()`.
    pub fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    /// `setPassword(password)`.
    pub fn set_password(&mut self, password: Option<String>) {
        self.password = password;
    }
}

impl PasswordProvider for SimplePasswordProvider {
    fn get_password(&self, _metadata: &Metadata) -> Option<String> {
        self.password.clone()
    }
}
