use mousecurve_dbus::EngineError;
use std::collections::HashMap;
use zbus::fdo::DBusProxy;
use zbus::message::Header;
use zbus_polkit::policykit1::{AuthorityProxy, CheckAuthorizationFlags, Subject};

pub async fn caller_uid(connection: &zbus::Connection, header: &Header<'_>) -> Result<u32, EngineError> {
    let sender = header.sender().ok_or_else(|| EngineError::NotAuthorized("unknown caller".into()))?;
    let bus = DBusProxy::new(connection).await?;
    bus.get_connection_unix_user(sender.clone().into())
        .await
        .map_err(|error| zbus::Error::FDO(Box::new(error)).into())
}

pub async fn authorize(
    connection: &zbus::Connection,
    header: &Header<'_>,
    action: &str,
) -> Result<(), EngineError> {
    let subject = Subject::new_for_message_header(header).map_err(|e| EngineError::NotAuthorized(e.to_string()))?;
    let authority = AuthorityProxy::new(connection).await?;
    let result = authority
        .check_authorization(&subject, action, &HashMap::new(), CheckAuthorizationFlags::ALLOW_USER_INTERACTION, "")
        .await?;
    if result.is_authorized {
        Ok(())
    } else {
        Err(EngineError::NotAuthorized(format!("not allowed to perform {action}")))
    }
}
