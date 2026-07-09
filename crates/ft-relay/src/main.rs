#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let bind = std::env::var("FT_RELAY_BIND").unwrap_or_else(|_| "0.0.0.0:4433".to_string());
    ft_relay::run(&bind).await
}
