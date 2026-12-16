#[allow(unused_imports)]
use atoman::{Level, Logger, Span, error, info, log, warn};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // init logger:
    Logger::init(".app/logs", 1000).await?;
    Logger::set_level(Level::INFO).await;

    // handle request:
    handle_transfer_request("987129485", 1337, "ACCOUNT-EUR-4412", "CARD-VISA-9981").await;

    // before exit, force write the logger buffer to disk:
    Logger::flush().await;
    Ok(())
}

#[log(sid = %session_id, uid = %user_id)]
async fn handle_transfer_request(
    session_id: &str,
    user_id: u64,
    source_account: &str,
    destination_account: &str,
) {
    info!(
        source = %source_account,
        destination = %destination_account,
        "Transfer request received"
    );

    if validate_source_balance(source_account, 500).await {
        let current_context = Span::current();
        let destination = destination_account.to_string();

        let task = tokio::spawn(
            async move {
                if let Err(e) = dispatch_to_gateway(&destination).await {
                    error!(error = %e, "Transfer pipeline aborted");
                }
            }
            .instrument(current_context),
        );

        let _ = task.await;
    } else {
        warn!(source = %source_account, "Transfer rejected: validation failed");
    }

    info!("Transfer request lifecycle ended");
}

#[log(account = %account_number)]
async fn validate_source_balance(account_number: &str, transaction_amount: u32) -> bool {
    let is_balance_valid = transaction_amount < 1000;

    if is_balance_valid {
        info!(amount = transaction_amount, "Balance check passed");
    } else {
        error!(
            amount = transaction_amount,
            "Balance check failed: insufficient funds"
        );
    }

    is_balance_valid
}

#[log(target = %destination_account)]
async fn dispatch_to_gateway(destination_account: &str) -> Result<(), &'static str> {
    info!("Routing transaction to external clearing network");
    execute_external_settlement().await
}

#[log()]
async fn execute_external_settlement() -> Result<(), &'static str> {
    let is_gateway_responsive = false;

    if is_gateway_responsive {
        info!("Settlement cleared by remote gateway");
        Ok(())
    } else {
        Err("Gateway timeout: remote clearing house did not respond")
    }
}
