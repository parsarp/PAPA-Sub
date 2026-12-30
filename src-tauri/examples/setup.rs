fn main() -> anyhow::Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .expect("Specify a model directory");
    papa_sub::model::install(dir.into(), |_| {})
}
