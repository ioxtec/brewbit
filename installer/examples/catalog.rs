fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).unwrap();
    let mut bytes = std::fs::read(path)?;
    let index = brewbit_installer::catalog::verify(&bytes)?;
    println!(
        "{} casks, {} direct packages",
        index.casks.len(),
        index
            .casks
            .values()
            .filter(|x| x.direct_pkg().is_some())
            .count()
    );
    bytes.pop();
    assert!(brewbit_installer::catalog::verify(&bytes).is_err());
    Ok(())
}
