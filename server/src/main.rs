#[tokio::main]
async fn main() -> anyhow::Result<()> {
    kr_server::run_from_env().await
}
