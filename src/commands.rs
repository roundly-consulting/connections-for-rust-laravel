//! The `connections:*` console commands, with the PHP twin's names, options and output.

use laravel::console::{Console, command};

use crate::connections;

/// Soft-deletes expired connections.
#[command("connections:prune")]
pub async fn prune(console: &mut Console) -> laravel::Result<u8> {
    let count = connections().await?.prune().await?;
    console.info(format!("Pruned {count} expired connection(s)."));
    Ok(0)
}

/// Dispatches a `ConnectionExpiring` event for each connection expiring soon.
#[command("connections:notify-expiring")]
pub async fn notify_expiring(
    /// Notify about connections expiring within this many days.
    #[arg(long, default_value_t = 7)]
    days: u32,
    console: &mut Console,
) -> laravel::Result<u8> {
    let count = connections().await?.notify_expiring(days).await?;
    console.info(format!("Notified {count} expiring connection(s)."));
    Ok(0)
}
