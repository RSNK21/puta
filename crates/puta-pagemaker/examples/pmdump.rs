fn main() {
    let path = std::env::args().nth(1).expect("usage: pmdump FILE");
    let data = std::fs::read(path).expect("read");
    match puta_pagemaker::dump(&data) {
        Ok(s) => print!("{s}"),
        Err(e) => eprintln!("{e}"),
    }
}
