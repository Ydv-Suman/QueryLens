// OS keychain integration for secure credential storage.
// Uses macOS Keychain, Windows Credential Manager, or Linux Secret Service.

use keyring::Entry;
use uuid::Uuid;
use crate::error::{QueryLensError, Result};

const SERVICE_NAME: &str = "com.sumanyadav.querylens";

/// Store a password in the OS keychain, keyed by connection profile ID.
pub fn store_password(connection_id: &Uuid, password: &str) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, &connection_id.to_string())
        .map_err(|e| QueryLensError::KeychainError(e.to_string()))?;
    entry
        .set_password(password)
        .map_err(|e| QueryLensError::KeychainError(e.to_string()))?;
    Ok(())
}

/// Retrieve a password from the OS keychain.
pub fn get_password(connection_id: &Uuid) -> Result<Option<String>> {
    let entry = Entry::new(SERVICE_NAME, &connection_id.to_string())
        .map_err(|e| QueryLensError::KeychainError(e.to_string()))?;
    match entry.get_password() {
        Ok(pw) => Ok(Some(pw)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(QueryLensError::KeychainError(e.to_string())),
    }
}

/// Delete a password from the OS keychain.
pub fn delete_password(connection_id: &Uuid) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, &connection_id.to_string())
        .map_err(|e| QueryLensError::KeychainError(e.to_string()))?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()), // Already gone, fine
        Err(e) => Err(QueryLensError::KeychainError(e.to_string())),
    }
}
